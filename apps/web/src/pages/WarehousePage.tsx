import { useState } from "react";
import type { Me } from "../api";
import { JournalPage } from "./JournalPage";
import { ReceiptPage } from "./ReceiptPage";
import { StockPage } from "./StockPage";
import { TransfersPage } from "./TransfersPage";
import { WriteoffPage } from "./WriteoffPage";

type WarehouseTab = "stock" | "receipt" | "writeoff" | "transfers" | "journal";

export function WarehousePage({ user }: { user: Me }) {
  const canManageStock = user.role !== "cashier";
  const tabs: Array<[WarehouseTab, string]> = [
    ["stock", "Остатки"],
    ...(canManageStock
      ? ([
          ["receipt", "Приход"],
          ["writeoff", "Списание"],
          ["transfers", "Перемещения"],
          ["journal", "Журнал"],
        ] as Array<[WarehouseTab, string]>)
      : []),
  ];
  const [tab, setTab] = useState<WarehouseTab>("stock");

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
      {tab === "stock" && <StockPage user={user} />}
      {tab === "receipt" && canManageStock && <ReceiptPage />}
      {tab === "writeoff" && canManageStock && <WriteoffPage />}
      {tab === "transfers" && canManageStock && <TransfersPage user={user} />}
      {tab === "journal" && canManageStock && <JournalPage />}
    </>
  );
}
