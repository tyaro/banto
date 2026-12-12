# ADR-0043: Switch the PostgreSQL target and attachment root through one startup configuration

> The Japanese [ADR-0043](0043-postgresql-cutover.md) is authoritative.

- Status: Accepted
- Date: 2026-12-13
- Related: [PostgreSQL operations §5](../design/postgresql-operations-design.md#5-復元ウィザード), [cutover and recovery design](../design/postgresql-cutover-design.md), [conventions](../conventions.md) §§1, 4, 6, 11, PRs #1235 and #1236

## Context

The server accepts the database and attachment root separately. A restart between updates can pair
restored rows with another generation of files. Attachment IDs can repeat across databases.
Operators must determine which pair was authorized even when the current database is unavailable.
Startup can also write initial settings and prune audit records before opening a listener.

## Decision

For managed, single-host PostgreSQL deployments, use one OS-protected local startup file.
Commit the old and new configuration IDs, selected pair, operation ID, generation and phase together.
Each configuration ID refers to fixed database, attachment and credential references.
Keep secrets out of the startup file and audit records. Use the same exclusion mechanism for startup
and cutover. Persist the decision to allow writes before the first possible write.
Persist a block on normal startup before backing up the current deployment. Repeat the backup
if the deployment resumes. Before each replacement, durably append the generation, phase and
configuration digest to a rollback-resistant log outside the restore scope. Once the log records
`opening`, prohibit rollback. Allow writes only after the startup file also commits. Only the startup
file selects the pair. Block startup unless the latest durable log entry can be verified and matches.
Before restoring the protected directory, block startup outside the
restore scope. Only an OS administrator may release the block after verifying the actual deployment.
Support only restore procedures that guarantee this block. Keep startup blocked if the decision is ambiguous.

## Alternatives considered

- **Replace one startup file** (accepted). The selected pair and phase remain readable when the application database is down.
  This requires testing replacement and synchronization on supported filesystems and enforcing the same
  checks on every managed startup path.
- **Update environment variables in sequence**. Existing launchers could do this, but a restart between
  updates or a partially inherited environment can yield a mixed pair. A missing value cannot safely be inferred.
- **Store a flag inside a database**. Choosing a database would already require a connection.
  An outage could prevent recovery, and the attachment directory cannot join the same transaction.
- **Write configuration and progress separately**. A crash can leave two conflicting versions.
  Use the safety copy record as evidence and give only the startup file authority to select the pair.

## Consequences

Existing environment-based deployments can continue. Enrollment requires explicitly registering the
configuration and retiring the old launch path. Missing or damaged managed state must block startup.
Once the log records `opening`, prohibit rollback even if the startup file has yet to be replaced.
Recovery can take longer. Retain both generations and the safety copy, and require recovery tests before release.
