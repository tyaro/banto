# ADR-0045 Device recovery and machine API access

> 日本語: [0045-lan-principals.md](0045-lan-principals.md)

Status: Accepted (approved by the owner on 2027-01-02; #1294 and #1295 shipped in v15.0.0, #1296 is deferred).

## Context

The operator confirmed that registered panels only need to resume work after restart. Human sessions can stay in memory, so #1296 is deferred. External processes need a separate audit identity.

## Decision

- Reuse the fixed grants from [ADR-0017](0017-credential-less-grant.en.md) on a managed, directly connected LAN. Check the actual peer address at issuance and on subsequent requests. Host configuration keeps old registrations out of restored databases. A fixed IP does not prove hardware identity. Do not use shared addresses or proxies. Reconsider enrollment codes if needed.
- Show a machine secret once and store its verifier and an existing role. Reuse authorization and audit on explicitly enabled business routes to avoid diverging permission models. Check revocation and expiry on each request. Only human administrators manage credentials.
- Both features default to off. Distinguish human, device and machine actors in the audit log without creating user rows for the latter two.
