use serde::Deserialize;
use sklad_domain::Permission;
use sklad_postgres::orders as repo;
use uuid::Uuid;

use crate::Service;
use crate::error::ServiceError;
use crate::inputs::{
    FulfillOrderInput, OfflineSyncInput, OfflineSyncOpInput, OfflineSyncOpResult,
    OfflineSyncResult, Principal, QtyLineInput, SaleInput, WriteoffInput,
};

#[derive(Debug, Deserialize)]
struct SalePayload {
    warehouse_id: Uuid,
    #[serde(default)]
    payment_method: Option<String>,
    #[serde(default)]
    payment_note: Option<String>,
    lines: Vec<QtyLineInput>,
}

#[derive(Debug, Deserialize)]
struct FulfillPayload {
    order_id: Uuid,
    payment_method: String,
    #[serde(default)]
    payment_note: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WriteoffPayload {
    warehouse_id: Uuid,
    lines: Vec<QtyLineInput>,
}

impl Service {
    pub async fn sync_offline(
        &self,
        principal: &Principal,
        input: OfflineSyncInput,
    ) -> Result<OfflineSyncResult, ServiceError> {
        self.require(principal, Permission::OfflineSync)?;
        if !matches!(input.device_kind.as_str(), "tauri" | "pwa") {
            return Err(ServiceError::field(
                "device_kind",
                "допустимо tauri или pwa",
            ));
        }
        if input.ops.is_empty() {
            return Ok(OfflineSyncResult {
                results: Vec::new(),
            });
        }
        if input.ops.len() > 100 {
            return Err(ServiceError::field(
                "ops",
                "не более 100 операций за запрос",
            ));
        }
        let mut ops = input.ops;
        ops.sort_by_key(|op| op.sequence);
        for pair in ops.windows(2) {
            if pair[0].sequence == pair[1].sequence {
                return Err(ServiceError::field("ops", "sequence должны быть уникальны"));
            }
        }

        {
            let mut conn = self.db.pool.acquire().await?;
            repo::insert_client_device(
                &mut conn,
                input.device_id,
                &input.device_kind,
                input.label.as_deref(),
                principal.user_id,
            )
            .await?;
        }

        let mut op_principal = principal.clone();
        op_principal.offline_device_id = Some(input.device_id);
        let mut results = Vec::with_capacity(ops.len());
        for op in ops {
            results.push(
                self.apply_offline_op(&op_principal, input.device_id, op)
                    .await?,
            );
        }
        Ok(OfflineSyncResult { results })
    }

    async fn apply_offline_op(
        &self,
        principal: &Principal,
        device_id: Uuid,
        op: OfflineSyncOpInput,
    ) -> Result<OfflineSyncOpResult, ServiceError> {
        if !matches!(op.kind.as_str(), "sale" | "writeoff" | "order_fulfill") {
            return Ok(OfflineSyncOpResult {
                client_op_id: op.client_op_id,
                sequence: op.sequence,
                status: "rejected".into(),
                document_id: None,
                error_code: Some("invalid_kind".into()),
                error_detail: Some("Неизвестный тип офлайн-операции".into()),
            });
        }
        let mut conn = self.db.pool.acquire().await?;
        if let Some((status, document_id, error_code, error_detail)) =
            repo::find_sync_op(&mut conn, device_id, op.client_op_id).await?
        {
            return Ok(OfflineSyncOpResult {
                client_op_id: op.client_op_id,
                sequence: op.sequence,
                status: if status == "applied" {
                    "duplicate".into()
                } else {
                    "rejected".into()
                },
                document_id,
                error_code,
                error_detail,
            });
        }
        if repo::sync_sequence_exists(&mut conn, device_id, op.sequence).await? {
            return Ok(OfflineSyncOpResult {
                client_op_id: op.client_op_id,
                sequence: op.sequence,
                status: "rejected".into(),
                document_id: None,
                error_code: Some("sequence_conflict".into()),
                error_detail: Some("Номер операции уже занят другой операцией".into()),
            });
        }

        let idempotency_key = format!("offline:{device_id}:{}", op.client_op_id);
        let outcome: Result<Option<Uuid>, ServiceError> = match op.kind.as_str() {
            "sale" => match serde_json::from_value::<SalePayload>(op.payload.clone()) {
                Ok(payload) => self
                    .post_sale(
                        principal,
                        &idempotency_key,
                        SaleInput {
                            register_id: None,
                            warehouse_id: Some(payload.warehouse_id),
                            payment_method: payload.payment_method,
                            payment_note: payload.payment_note,
                            lines: payload.lines,
                        },
                    )
                    .await
                    .map(|result| Some(result.document.id)),
                Err(error) => Err(ServiceError::field("payload", error.to_string())),
            },
            "writeoff" => match serde_json::from_value::<WriteoffPayload>(op.payload.clone()) {
                Ok(payload) => self
                    .post_writeoff(
                        principal,
                        &idempotency_key,
                        WriteoffInput {
                            warehouse_id: payload.warehouse_id,
                            lines: payload.lines,
                        },
                    )
                    .await
                    .map(|result| Some(result.document.id)),
                Err(error) => Err(ServiceError::field("payload", error.to_string())),
            },
            "order_fulfill" => match serde_json::from_value::<FulfillPayload>(op.payload.clone()) {
                Ok(payload) => self
                    .fulfill_order(
                        principal,
                        payload.order_id,
                        FulfillOrderInput {
                            payment_method: payload.payment_method,
                            payment_note: payload.payment_note,
                        },
                    )
                    .await
                    .map(|_| None),
                Err(error) => Err(ServiceError::field("payload", error.to_string())),
            },
            other => Err(ServiceError::field(
                "kind",
                format!("неизвестный тип офлайн-операции: {other}"),
            )),
        };

        let (status, document_id, error_code, error_detail) = match outcome {
            Ok(document_id) => ("applied", document_id, None, None),
            Err(error) => (
                "rejected",
                None,
                Some(error.code.to_owned()),
                Some(error.detail.clone()),
            ),
        };
        let mut conn = self.db.pool.acquire().await?;
        repo::insert_sync_op(
            &mut conn,
            device_id,
            op.sequence,
            op.client_op_id,
            principal.user_id,
            &op.kind,
            &op.payload,
            status,
            document_id,
            error_code.as_deref(),
            error_detail.as_deref(),
            op.occurred_at,
        )
        .await?;
        Ok(OfflineSyncOpResult {
            client_op_id: op.client_op_id,
            sequence: op.sequence,
            status: status.to_owned(),
            document_id,
            error_code,
            error_detail,
        })
    }
}
