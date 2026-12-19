import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  api,
  errorText,
  type Me,
  type Register,
  type Warehouse,
} from "../api";
import { ErrorBanner, Notice } from "../components";

export function PlacesPage({ user }: { user: Me }) {
  const canManage = user.role === "admin";
  const [warehouses, setWarehouses] = useState<Warehouse[]>([]);
  const [registers, setRegisters] = useState<Register[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      const [warehouseList, registerList] = await Promise.all([
        api<Warehouse[]>("/warehouses"),
        api<Register[]>("/registers"),
      ]);
      setWarehouses(warehouseList);
      setRegisters(registerList);
    } catch (err) {
      setError(errorText(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const warehouseName = (id: string) =>
    warehouses.find((warehouse) => warehouse.id === id)?.name ?? "—";

  return (
    <>
      <div className="page-head">
        <div>
          <h2>Склады и кассы</h2>
          <p>
            Склад — место хранения остатка. Касса привязана к складу и получает собственную
            локацию для будущего офлайн-резерва.
          </p>
        </div>
      </div>
      <ErrorBanner message={error} />
      <Notice message={notice} />

      <div className="places-grid">
        <WarehousesPanel
          warehouses={warehouses}
          canManage={canManage}
          onCreated={() => {
            setNotice("Склад создан");
            void load();
          }}
          onError={setError}
        />
        <RegistersPanel
          warehouses={warehouses}
          registers={registers}
          warehouseName={warehouseName}
          canManage={canManage}
          onCreated={() => {
            setNotice("Касса создана");
            void load();
          }}
          onError={setError}
        />
      </div>
    </>
  );
}

function WarehousesPanel({
  warehouses,
  canManage,
  onCreated,
  onError,
}: {
  warehouses: Warehouse[];
  canManage: boolean;
  onCreated: () => void;
  onError: (message: string) => void;
}) {
  const [code, setCode] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    onError("");
    try {
      await api<Warehouse>("/warehouses", { body: { code, name } });
      setCode("");
      setName("");
      onCreated();
    } catch (err) {
      onError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel">
      <header className="panel-head">
        <h3>Склады</h3>
        <span className="badge badge-neutral">{warehouses.length}</span>
      </header>
      <div className="panel-body">
        <div className="simple-list">
          {warehouses.map((warehouse) => (
            <div className="simple-row" key={warehouse.id}>
              <div>
                <strong>{warehouse.name}</strong>
                <div className="cell-sub mono">{warehouse.code}</div>
              </div>
              <span className={`badge ${warehouse.is_active ? "badge-ok" : "badge-neutral"}`}>
                {warehouse.is_active ? "Активен" : "Отключён"}
              </span>
            </div>
          ))}
          {warehouses.length === 0 && <div className="muted">Складов пока нет.</div>}
        </div>

        {canManage && (
          <form className="inline-create" onSubmit={submit}>
            <div className="form-grid">
              <label className="field">
                <span>Код</span>
                <input
                  className="input mono"
                  value={code}
                  onChange={(event) => setCode(event.target.value)}
                  placeholder="MAIN"
                  required
                />
              </label>
              <label className="field">
                <span>Название</span>
                <input
                  className="input"
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                  placeholder="Основной склад"
                  required
                />
              </label>
            </div>
            <button className="button button-primary" type="submit" disabled={busy}>
              {busy ? "Создаём…" : "Добавить склад"}
            </button>
          </form>
        )}
      </div>
    </section>
  );
}

function RegistersPanel({
  warehouses,
  registers,
  warehouseName,
  canManage,
  onCreated,
  onError,
}: {
  warehouses: Warehouse[];
  registers: Register[];
  warehouseName: (id: string) => string;
  canManage: boolean;
  onCreated: () => void;
  onError: (message: string) => void;
}) {
  const [warehouseId, setWarehouseId] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!warehouseId && warehouses.length > 0) {
      setWarehouseId(warehouses[0].id);
    }
  }, [warehouseId, warehouses]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    onError("");
    try {
      await api<Register>("/registers", {
        body: { warehouse_id: warehouseId, name },
      });
      setName("");
      onCreated();
    } catch (err) {
      onError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="panel">
      <header className="panel-head">
        <h3>Кассы</h3>
        <span className="badge badge-neutral">{registers.length}</span>
      </header>
      <div className="panel-body">
        <div className="simple-list">
          {registers.map((register) => (
            <div className="simple-row" key={register.id}>
              <div>
                <strong>{register.name}</strong>
                <div className="cell-sub">{warehouseName(register.warehouse_id)}</div>
              </div>
              <span className={`badge ${register.is_active ? "badge-ok" : "badge-neutral"}`}>
                {register.is_active ? "Активна" : "Отключена"}
              </span>
            </div>
          ))}
          {registers.length === 0 && <div className="muted">Касс пока нет.</div>}
        </div>

        {canManage && (
          <form className="inline-create" onSubmit={submit}>
            <div className="form-grid">
              <label className="field">
                <span>Склад</span>
                <select
                  className="select"
                  value={warehouseId}
                  onChange={(event) => setWarehouseId(event.target.value)}
                  required
                >
                  <option value="">Выберите склад</option>
                  {warehouses.map((warehouse) => (
                    <option key={warehouse.id} value={warehouse.id}>
                      {warehouse.name}
                    </option>
                  ))}
                </select>
              </label>
              <label className="field">
                <span>Название</span>
                <input
                  className="input"
                  value={name}
                  onChange={(event) => setName(event.target.value)}
                  placeholder="Касса 1"
                  required
                />
              </label>
            </div>
            <button
              className="button button-primary"
              type="submit"
              disabled={busy || warehouses.length === 0}
            >
              {busy ? "Создаём…" : "Добавить кассу"}
            </button>
          </form>
        )}
      </div>
    </section>
  );
}
