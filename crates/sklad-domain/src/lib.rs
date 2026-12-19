use std::fmt;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_AMOUNT: Decimal = Decimal::from_parts(0x107a_3fff, 0x5af3, 0, false, 2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Admin,
    Manager,
    Cashier,
    Storekeeper,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Admin, Role::Manager, Role::Cashier, Role::Storekeeper];

    pub const fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Manager => "manager",
            Role::Cashier => "cashier",
            Role::Storekeeper => "storekeeper",
        }
    }

    pub fn can(self, permission: Permission) -> bool {
        use Permission::*;
        match self {
            Role::Admin => true,
            Role::Manager => matches!(
                permission,
                WarehousesRead
                    | RegistersRead
                    | CatalogRead
                    | CatalogWrite
                    | PurchasePriceRead
                    | StockRead
                    | LedgerRead
                    | ReceiptCreate
                    | WriteoffCreate
                    | RegisterTopup
                    | RegisterReturn
                    | SaleCreate
                    | SalesReadAll
                    | SalesReadOwn
                    | OrdersRead
                    | OrdersWrite
                    | OrderFulfill
                    | TransfersCreate
                    | OfflineSync
            ),
            Role::Cashier => matches!(
                permission,
                WarehousesRead
                    | RegistersRead
                    | CatalogRead
                    | StockRead
                    | SaleCreate
                    | SalesReadOwn
                    | OrdersRead
                    | OrderFulfill
                    | OfflineSync
            ),
            Role::Storekeeper => matches!(
                permission,
                WarehousesRead
                    | RegistersRead
                    | CatalogRead
                    | CatalogWrite
                    | PurchasePriceRead
                    | StockRead
                    | LedgerRead
                    | ReceiptCreate
                    | WriteoffCreate
                    | OrdersRead
                    | TransfersCreate
                    | OfflineSync
            ),
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Role {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "admin" => Ok(Role::Admin),
            "manager" => Ok(Role::Manager),
            "cashier" => Ok(Role::Cashier),
            "storekeeper" => Ok(Role::Storekeeper),
            other => Err(DomainError::InvalidRole(other.to_owned())),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    UsersManage,
    WarehousesRead,
    WarehousesManage,
    RegistersRead,
    RegistersManage,
    CatalogRead,
    CatalogWrite,
    PurchasePriceRead,
    StockRead,
    LedgerRead,
    ReceiptCreate,
    WriteoffCreate,
    RegisterTopup,
    RegisterReturn,
    SaleCreate,
    SalesReadAll,
    SalesReadOwn,
    OrdersRead,
    OrdersWrite,
    OrderFulfill,
    TransfersCreate,
    OfflineSync,
    ApiTokensManage,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DomainError {
    #[error("неизвестная роль: {0}")]
    InvalidRole(String),
    #[error("цена должна быть неотрицательной и иметь не более 2 знаков после запятой")]
    InvalidMoney,
    #[error("цена превышает допустимый максимум")]
    MoneyOverflow,
    #[error("количество должно быть положительным")]
    InvalidQuantity,
    #[error("итог по строке превышает допустимый максимум")]
    LineTotalOverflow,
}

/// Validates a monetary value and rejects values that PostgreSQL NUMERIC(14,2) cannot hold.
pub fn validate_money(value: Decimal) -> Result<Decimal, DomainError> {
    if value.is_sign_negative() || value.scale() > 2 {
        return Err(DomainError::InvalidMoney);
    }
    if value > MAX_AMOUNT {
        return Err(DomainError::MoneyOverflow);
    }
    let mut value = value.round_dp(2);
    value.rescale(2);
    Ok(value)
}

pub fn validate_positive_qty(qty: i64) -> Result<i64, DomainError> {
    if qty <= 0 {
        return Err(DomainError::InvalidQuantity);
    }
    Ok(qty)
}

pub fn line_total(unit_price: Decimal, qty: i64) -> Result<Decimal, DomainError> {
    let price = validate_money(unit_price)?;
    let qty = validate_positive_qty(qty)?;
    let mut total = price
        .checked_mul(Decimal::from(qty))
        .ok_or(DomainError::LineTotalOverflow)?;
    if total > MAX_AMOUNT || total.scale() > 2 {
        return Err(DomainError::LineTotalOverflow);
    }
    total.rescale(2);
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::prelude::FromPrimitive;

    #[test]
    fn permission_matrix_is_explicit() {
        let rows: &[(Permission, [bool; 4])] = &[
            (Permission::UsersManage, [true, false, false, false]),
            (Permission::WarehousesManage, [true, false, false, false]),
            (Permission::RegistersManage, [true, false, false, false]),
            (Permission::CatalogRead, [true, true, true, true]),
            (Permission::CatalogWrite, [true, true, false, true]),
            (Permission::PurchasePriceRead, [true, true, false, true]),
            (Permission::StockRead, [true, true, true, true]),
            (Permission::LedgerRead, [true, true, false, true]),
            (Permission::ReceiptCreate, [true, true, false, true]),
            (Permission::WriteoffCreate, [true, true, false, true]),
            (Permission::RegisterTopup, [true, true, false, false]),
            (Permission::RegisterReturn, [true, true, false, false]),
            (Permission::SaleCreate, [true, true, true, false]),
            (Permission::SalesReadAll, [true, true, false, false]),
            (Permission::SalesReadOwn, [true, true, true, false]),
            (Permission::OrdersRead, [true, true, true, true]),
            (Permission::OrdersWrite, [true, true, false, false]),
            (Permission::OrderFulfill, [true, true, true, false]),
            (Permission::TransfersCreate, [true, true, false, true]),
            (Permission::OfflineSync, [true, true, true, true]),
            (Permission::ApiTokensManage, [true, false, false, false]),
        ];
        for (permission, expected) in rows {
            for (role, expected) in Role::ALL.into_iter().zip(expected) {
                assert_eq!(
                    role.can(*permission),
                    *expected,
                    "role {role} permission {permission:?}"
                );
            }
        }
    }

    #[test]
    fn money_and_qty_validation() {
        let price = Decimal::from_str_exact("150.00").unwrap();
        assert_eq!(line_total(price, 3).unwrap().to_string(), "450.00");
        assert!(validate_money(Decimal::from_str_exact("-1.00").unwrap()).is_err());
        assert!(validate_money(Decimal::from_f64(1.005).unwrap()).is_err());
        assert!(validate_positive_qty(0).is_err());
        assert_eq!(validate_money(Decimal::ZERO).unwrap(), Decimal::ZERO);
    }
}
