// Checks for the Microsoft Entra ID sign-in of the connection form (src/connForm.ts, entraMethodOf in
// src/migrateParse.ts): which fields each method shows and what a JDBC URL with authentication=ActiveDirectory… fills.
// node --experimental-strip-types --no-warnings dev/entra-check.ts
import assert from "node:assert/strict";
import { ENTRA_METHODS, applyJdbcUrl, entraNeedsSecret, isEntra, supportsEntra, visibleFields } from "../src/connForm.ts";
import { entraMethodOf } from "../src/migrateParse.ts";
import { exportConnectionsJson, parseConnectionsJson } from "../src/connTree.ts";
import { emptyConn, type ConnConfig } from "../src/types.ts";

const conn = (patch: Partial<ConnConfig>): ConnConfig => ({ ...emptyConn(patch.kind ?? "mssql"), ...patch });

// Only SQL Server, PostgreSQL and MySQL have it.
assert.deepEqual((["mssql", "postgres", "mysql", "sqlite", "informix", "odbc"] as const).filter(supportsEntra), ["mssql", "postgres", "mysql"]);
assert.equal(isEntra(conn({ kind: "mssql", authMethod: "entra-auto" })), true);
assert.equal(isEntra(conn({ kind: "mssql", authMethod: "" })), false);
assert.equal(isEntra(conn({ kind: "mssql" })), false);
assert.equal(isEntra(conn({ kind: "sqlite", authMethod: "entra-auto" })), false, "SQLite has no Entra ID");
assert.equal(isEntra(conn({ kind: "informix", authMethod: "entra-auto" })), false);

// Without a method nothing changes: the selector is there, the Entra fields are not.
let shown = visibleFields(conn({ kind: "mssql" }));
assert.equal(shown.entra, true);
assert.equal(shown.entraTenant || shown.entraClient, false);
assert.equal(shown.user && shown.password && shown.integratedAuth, true);
assert.equal(shown.userLabel, "Usuario");
assert.equal(shown.passwordLabel, "Contraseña");
assert.equal(visibleFields(conn({ kind: "sqlite" })).entra, false);
assert.equal(visibleFields(conn({ kind: "informix" })).entra, false);

// Browser: an optional account, no password, no Windows checkbox, tenant and client.
shown = visibleFields(conn({ kind: "mssql", authMethod: "entra-auto" }));
assert.deepEqual([shown.user, shown.password, shown.savePassword, shown.integratedAuth, shown.entraTenant, shown.entraClient], [true, false, false, false, true, true]);
assert.equal(shown.userLabel, "Cuenta (opcional)");
assert.ok(shown.entraHint.length > 0);

// User and password of the account.
shown = visibleFields(conn({ kind: "postgres", authMethod: "entra-password" }));
assert.deepEqual([shown.user, shown.password, shown.entraClient], [true, true, true]);
assert.equal(shown.userLabel, "Cuenta de Entra ID");
assert.equal(shown.passwordLabel, "Contraseña");

// Service principal: no user, the secret in the password field, tenant and client.
shown = visibleFields(conn({ kind: "mysql", authMethod: "entra-sp" }));
assert.deepEqual([shown.user, shown.password, shown.entraTenant, shown.entraClient], [false, true, true, true]);
assert.equal(shown.passwordLabel, "Secreto del cliente");

// Azure CLI: nothing to type but the tenant.
shown = visibleFields(conn({ kind: "mssql", authMethod: "entra-cli" }));
assert.deepEqual([shown.user, shown.password, shown.entraTenant, shown.entraClient], [false, false, true, false]);

// A pasted token: only the token, labelled as such.
shown = visibleFields(conn({ kind: "mssql", authMethod: "entra-token" }));
assert.deepEqual([shown.password, shown.entraTenant, shown.entraClient], [true, false, false]);
assert.equal(shown.passwordLabel, "Token de acceso");

// Entra wins over a Windows-authentication flag left on by an earlier edit.
shown = visibleFields(conn({ kind: "mssql", integratedAuth: true, authMethod: "entra-auto" }));
assert.deepEqual([shown.user, shown.integratedAuth], [true, false]);

// Which methods keep a secret (the connection may then need it asked for before connecting).
assert.deepEqual(ENTRA_METHODS.filter((m) => entraNeedsSecret(m.value)).map((m) => m.value), ["entra-password", "entra-sp", "entra-token"]);
assert.equal(entraNeedsSecret(undefined), false);
assert.equal(entraNeedsSecret(""), false);
assert.deepEqual(ENTRA_METHODS.map((m) => m.value), ["entra-auto", "entra-password", "entra-sp", "entra-cli", "entra-token"], "the values the core reads (src-tauri/src/entra.rs)");

// JDBC: authentication=ActiveDirectory… of the SQL Server driver.
assert.equal(entraMethodOf("ActiveDirectoryInteractive"), "entra-auto");
assert.equal(entraMethodOf("ActiveDirectoryDefault"), "entra-auto");
assert.equal(entraMethodOf("ActiveDirectoryPassword"), "entra-password");
assert.equal(entraMethodOf("ActiveDirectoryServicePrincipal"), "entra-sp");
assert.equal(entraMethodOf(" activedirectoryazcli "), "entra-cli");
assert.equal(entraMethodOf("ActiveDirectoryIntegrated"), "", "Windows / Kerberos is not Entra sign-in");
assert.equal(entraMethodOf("NotSpecified"), "");

const url = "jdbc:sqlserver://srv.example.net:1433;databaseName=crm;authentication=ActiveDirectoryInteractive;encrypt=true";
let applied = applyJdbcUrl(conn({ kind: "mssql" }), url)!;
assert.equal(applied.cfg.authMethod, "entra-auto");
assert.equal(applied.cfg.integratedAuth, false);
assert.equal(applied.cfg.host, "srv.example.net");
assert.ok(applied.notes[0].includes("Microsoft Entra ID"), applied.notes[0]);
assert.ok(!applied.notes.join(" ").includes("authentication"), "the parameter is used, not reported as ignored");

// Another URL on the same form clears the method; a Windows one is still Windows.
applied = applyJdbcUrl(applied.cfg, "jdbc:sqlserver://srv2:1433;databaseName=crm;integratedSecurity=true")!;
assert.equal(applied.cfg.authMethod, "");
assert.equal(applied.cfg.integratedAuth, true);
applied = applyJdbcUrl(applied.cfg, "jdbc:sqlserver://srv3:1433;user=app;password=x")!;
assert.equal(applied.cfg.authMethod, "");
assert.equal(applied.cfg.integratedAuth, false);

// Export and import: the method travels only when set, with its tenant and client; a file without it is unchanged.
const plain = JSON.parse(exportConnectionsJson([conn({ kind: "mssql", name: "a" })], [], new Date())).connections[0];
assert.ok(!("authMethod" in plain) && !("entraTenant" in plain) && !("entraClientId" in plain), "no Entra keys without a method");
const entraConn = conn({ kind: "postgres", name: "b", authMethod: "entra-sp", entraTenant: "contoso.onmicrosoft.com", entraClientId: "0000-1111", password: "secret" });
const exported = exportConnectionsJson([entraConn], [], new Date());
assert.ok(!exported.includes("secret"), "the secret never travels");
const back = parseConnectionsJson(exported).connections[0];
assert.deepEqual([back.authMethod, back.entraTenant, back.entraClientId, back.integratedAuth], ["entra-sp", "contoso.onmicrosoft.com", "0000-1111", false]);
const noMethod = parseConnectionsJson(JSON.stringify({ format: "celer-connections", version: 1, connections: [{ kind: "mssql", authMethod: "bogus", entraTenant: "x" }] })).connections[0];
assert.equal(noMethod.authMethod, undefined, "an unknown method is not taken");
assert.equal(noMethod.entraTenant, undefined);

console.log("entra-check: ok");
