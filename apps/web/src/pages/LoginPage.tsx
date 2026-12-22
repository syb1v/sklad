import { useState, type FormEvent } from "react";
import { api, errorText, isDesktopRuntime, setDesktopToken, type LoginResponse, type Me } from "../api";
import { ErrorBanner, Icon, ThemeToggle } from "../components";

export function LoginPage({
  onLogin,
}: {
  onLogin: (user: Me, csrf: string) => void;
}) {
  const [login, setLogin] = useState("admin");
  const [password, setPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  async function submit(event: FormEvent) {
    event.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const response = await api<LoginResponse>("/auth/login", {
        body: { login, password },
        desktop: isDesktopRuntime(),
      });
      if (response.token) setDesktopToken(response.token);
      onLogin(
        { id: response.user.id, login: response.user.login, role: response.user.role },
        response.csrf_token,
      );
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="login-shell">
      <section className="login-brand">
        <div className="login-brand-top">
          <span className="brand-mark">С</span>
          <span>SKLAD / BORYAN</span>
        </div>
        <div className="login-lockup">
          <h1>СКЛАД</h1>
          <p>
            Остатки, приход, списание и продажи — в одном журнале. Один склад может быть
            основным, но не обязан быть единственным.
          </p>
        </div>
        <div className="barcode" aria-hidden="true">
          {[2, 1, 3, 1, 2, 4, 1, 1, 3, 2, 1, 4, 2, 1, 1, 3, 2, 1, 4, 1, 2, 3, 1, 2].map(
            (width, index) => (
              <span key={index} style={{ width: `${width + 1}px` }} />
            ),
          )}
        </div>
      </section>

      <section className="login-form-side">
        <div className="login-theme">
          <ThemeToggle />
        </div>
        <form className="login-form" onSubmit={submit}>
          <h2>Вход в рабочее место</h2>
          <p className="lead">Учётные записи создаёт администратор магазина.</p>
          <ErrorBanner message={error} />
          <div className="stack">
            <label className="field">
              <span>Логин</span>
              <input
                className="input"
                value={login}
                onChange={(event) => setLogin(event.target.value)}
                autoComplete="username"
                required
              />
            </label>
            <label className="field">
              <span>Пароль</span>
              <input
                className="input"
                type="password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                autoComplete="current-password"
                required
                autoFocus
              />
            </label>
            <button className="button button-primary" type="submit" disabled={busy}>
              <Icon name="logout" />
              {busy ? "Проверяем…" : "Войти"}
            </button>
          </div>
          <div className="login-foot">
            Сессия хранится в защищённой cookie. Для локального теста сервер работает без HTTPS.
          </div>
        </form>
      </section>
    </div>
  );
}
