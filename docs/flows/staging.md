# Staging services

[All flows](README.md) · [Previous · Learning](learning.md)

## 10 · Tracing a staging request

The browser loads the Leptos site from Render. The site rewrites requests under /api to the Axum service in Singapore. The API checks permissions before granting access to private data.

```mermaid
flowchart TD
    A["Browser opens the Render site"] --> B["Site forwards API requests to Axum"]
    B --> C{"Operation?"}
    C -->|Records| D["Read or write data in Neon PostgreSQL"]
    C -->|Invitation| E["Save pending teacher in Neon"]
    E --> F["Resend sends the setup link"]
    F --> G["Teacher opens the Render site"]
    C -->|Files| H["API checks access and manages private R2 files"]
    H --> I["Downloads and homework go through the API"]
    H --> J["Direct lesson upload uses signed part URLs"]
```

**Check** Test both health endpoints after a deploy. A healthy database does not prove email delivery or file access. Verify each separately with a controlled mailbox and synthetic files.

| What to check | Where to look | Expected result |
| --- | --- | --- |
| Site routing | [Site health](https://etp-web-staging.onrender.com/api/health) and [API health](https://etp-api-staging.onrender.com/api/health) | Both return 200 and report a healthy database. HTML from the site path suggests a rewrite issue. |
| Invitation | [Sender and DNS](../../deploy/render.md#teacher-invitation-email) | The email comes from `noreply@mail.ourenglishdesk.fyi` and the link opens the frontend. |
| Direct lesson attachment | [Upload guide](../../README.md#private-lesson-storage) | The browser uploads parts to private R2, then sends the part identifiers to the API for completion. |
| Student download | [Access map](classroom.md#05--finding-a-missing-lesson) | A published file opens for an eligible student. Removing enrollment blocks a new download. |

Staging uses synthetic data. Deployments are manual. Production remains disabled. Keep [release checks](../../checklist.md#step-18--production-deployment) separate from the results of individual tests.

[Render guide](../../deploy/render.md) · [Storage implementation](../../backend/src/materials.rs) · [Invitation service](../../backend/src/invitations.rs)
