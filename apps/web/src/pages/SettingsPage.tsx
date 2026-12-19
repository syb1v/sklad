import { useState } from "react";
import type { Me } from "../api";
import { ApiTokensPage } from "./ApiTokensPage";
import { PlacesPage } from "./PlacesPage";
import { UsersPage } from "./UsersPage";

type SettingsTab = "places" | "api" | "users";

export function SettingsPage({ user }: { user: Me }) {
  const isAdmin = user.role === "admin";
  const tabs: Array<[SettingsTab, string]> = [
    ["places", "Склады"],
    ...(isAdmin ? ([["api", "API"], ["users", "Пользователи"]] as Array<[SettingsTab, string]>) : []),
  ];
  const [tab, setTab] = useState<SettingsTab>("places");

  return (
    <>
      <div className="subnav" role="tablist" aria-label="Настройки">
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
      {tab === "places" && <PlacesPage user={user} />}
      {tab === "api" && isAdmin && <ApiTokensPage />}
      {tab === "users" && isAdmin && <UsersPage current={user} />}
    </>
  );
}
