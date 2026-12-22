import { useState } from "react";
import type { Me } from "../api";
import { JournalPage } from "./JournalPage";
import { ReceiptPage } from "./ReceiptPage";
import { TransfersPage } from "./TransfersPage";
import { WriteoffPage } from "./WriteoffPage";

type WarehouseTab = "receipt" | "writeoff" | "transfers" | "journal";

export function WarehousePage({ user }: { user: Me }) {
  const canManageStock = user.role !== "cashier";
  const tabs: Array<[WarehouseTab, string]> = canManageStock
    ? [
        ["receipt", "Приход"],
        ["writeoff", "Списание"],
        ["transfers", "Перемещения"],
        ["journal", "Журнал"],
      ]
    : [];
  const [tab, setTab] = useState<WarehouseTab>("receipt");

  if (!canManageStock) return null;

  return (
    <>
      <div className="subnav" role="tablist" aria-label="Склад">
        {tabs.map(([key, label]) => (
          <button
            key={key}
            type="button"
            role="tab"
            aria-selected={tab === key}
            className={tab === key ? "active" : ""}
            onClick={() => setTab(key)}
          >
            {label}
          </button>
        ))}
      </div>
      {tab === "receipt" && <ReceiptPage />}
      {tab === "writeoff" && <WriteoffPage />}
      {tab === "transfers" && <TransfersPage user={user} />}
      {tab === "journal" && <JournalPage />}
    </>
  );
}
