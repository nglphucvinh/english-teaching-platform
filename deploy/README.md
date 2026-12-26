# Linux VM deployment fallback

**For Step 18, start with the [Render, Neon and R2 guide](render.md).** The Compose, SSH, GitHub production job and snapshot commands below apply only to a self-managed Linux host.

The VM package supports ARM64 Linux by default and also runs on x86-64 Linux. Both use Docker Compose, PostgreSQL 19 and Caddy. The browser calls the API on the same HTTPS origin. Only Caddy publishes ports. Lesson files, homework and recordings share a private Cloudflare R2 Standard bucket. Expect a short interruption on upgrades. The database and certificate volumes depend on this host.

Deployment is off by default. Merging the PR alone does not publish a site or provision paid resources.

## 1. Prepare an isolated staging instance first

1. Choose an Ubuntu 24.04 ARM64 or x86-64 VM. Confirm the region, capacity, costs and DNS name. Install Docker Engine, Compose v2 with `--wait`, Bash, coreutils, curl, tar, flock and shasum. Allow inbound TCP 80 and 443 for Caddy in the provider network rules and host firewall. Restrict SSH to trusted deployment sources. Point DNS at the host. Use DNS-only records when testing large proxied assignment uploads.
2. Use a dedicated SSH deployment account. Docker access is effectively root access on the host. Create `~/platform/releases` with mode 0700. Place [the environment file](production.env.example) at `~/platform/production.env` with mode 0600, owned by this account. Use bare values without quotes, one per line. Leave application variables unset in the login shell so Compose reads this file.
3. Set `DOMAIN` to the DNS name without a scheme. Generate independent random 64-character hex strings for `POSTGRES_PASSWORD` and `JWT_SECRET`, for example by running `openssl rand -hex 32` twice. Save them in a secrets manager. Changing the database password in the file alone does not rotate an initialized PostgreSQL password. Rotating the JWT secret signs everyone out.
4. Set up storage below. Leave `GROQ_API_KEY` and `OPENAI_API_KEY` empty until external processing and billing alerts are approved. The backend provider selected with `SPEAKING_PROVIDER` enables homework transcription and [automatic Speaking previews](../README.md#transcriber-api-and-deployment) for authorized recordings. Keep the database recovery credential separate from the app. Do not deploy demo seeds.
5. Before first public use, apply [the administrator bootstrap procedure](../README.md#administrator-setup-and-accounts) inside the API container. From the current release directory, pipe the password on standard input to `docker compose --env-file ~/platform/production.env exec -T api platform bootstrap-admin admin@example.com "Platform Admin"` with the intended identity.

### Check the CPU before enabling deployments

On the VM, compare `uname -m` with `docker info --format '{{.Architecture}}'`. Both should identify the same CPU. Use the **repository** variable `DEPLOY_ARCH` because CI needs it before the protected deployment job runs.

| Host architecture | DEPLOY_ARCH | Production artifact |
| --- | --- | --- |
| ARM64 (`aarch64`) | `arm64` (default) | `production-release-arm64` |
| x86-64 (`x86_64`) | `amd64` | `production-release-amd64` |

CI builds the web frontend once. Two [native Linux runners](https://docs.github.com/en/actions/reference/runners/github-hosted-runners) build the API from the same tested commit, start the backup tool, and verify PostgreSQL, the API and the homepage over HTTPS. Only the selected architecture produces a deployable archive on an enabled push to main. The host checks the backend executable before changing any containers. If the checks disagree, fix the repository setting and build a new release. Use a previous release for the same CPU when rolling back.

Keep verified backups outside this instance. To move an existing installation between CPU architectures, restore a logical database dump and the matching objects using the recovery drill below.

## 2. Configure private storage

Create separate staging and production buckets. Disable public access, including r2.dev and public custom domains. Issue a [bucket-specific Object Read & Write token](https://developers.cloudflare.com/r2/api/s3/tokens/) for each environment. Configure `MATERIALS_BUCKET`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY` and `AWS_ENDPOINT=https://<account-id>.r2.cloudflarestorage.com`. Compose supplies region `auto` and enables direct lesson uploads. Keep these values identical across replicas. Copy existing objects with keys intact before switching providers.

Replace the sample origin in [r2-cors.json](r2-cors.json) with the exact site origin, including HTTPS. Apply it in the [R2 CORS settings](https://developers.cloudflare.com/r2/buckets/cors/). The browser needs PUT and permission to read ETag. Keep GET private. Configure a [lifecycle rule](https://developers.cloudflare.com/r2/buckets/object-lifecycles/) to abort incomplete multipart uploads after one day. Exclude completed files from expiration until a retention policy is approved. Set billing alerts, monitor bytes and request counts, and investigate overdue rows in `material_cleanup`.

### Direct lesson upload

Migration 0020 stores pending uploads. The API reserves course capacity and signs [part URLs](https://developers.cloudflare.com/r2/api/s3/presigned-urls/) for a teacher's draft. URLs expire after 15 minutes. Treat them as temporary credentials and exclude them from logs. The browser PUTs 8 MiB parts and retries a failed part twice. After a reload or expiry, attach the file again. Pending reservations still count until cleanup.

The API completes the upload, verifies actual size, streams the object to temporary disk for the existing PDF or PPTX checks, then rechecks ownership, session, draft status and version before attaching it. The 200 MiB file and 2 GiB or 200 file course limits apply. Part URLs do not cap individual request sizes. Oversized objects cannot be linked but can consume temporary storage until cleanup. Limit teacher access to trusted accounts. Downloads remain authenticated. Assignment files and audio still pass through the API. Keep the [capacity and upload safety requirements](../README.md#private-lesson-storage), including malware scanning before accepting untrusted content.

## 3. Release and approval

1. Create the [GitHub environment](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments) named `production`. Allow only `main` and require a reviewer. Keep deployments disabled if the repository plan cannot enforce these protections. Protect changes to the workflow, scripts and main branch.
2. Add environment variables `DEPLOY_HOST` and `DEPLOY_USER`. Add environment secrets `DEPLOY_KEY` (dedicated SSH private key) and `DEPLOY_KNOWN_HOSTS` (host entry verified out of band). The runtime secrets stay on the host.
3. After staging and recovery checks, set repository variable `PRODUCTION_ENABLED=true`. Only a subsequent push to main can deploy. Pull requests run the checks and an isolated Linux stack test. The production build uses an optimized backend. Both use a Trunk release built with `PLATFORM_SAME_ORIGIN=1`.
4. Review the SHA and backup before approval. The job rejects superseded commits, transfers the tested archive over SSH and starts Compose. The API applies migrations, then Caddy serves the frontend. The release script checks the database through HTTPS and compares the homepage with the packaged file before updating `~/platform/current`.
5. On failure, inspect `docker compose --env-file ~/platform/production.env ps` and service logs in the failed release directory. The symlink records the last successful verification. It does not switch running containers back. Disable further deployments. If the database remains compatible, run `bash release.sh` from the previous release. Otherwise restore the matching snapshot on a clean host and verify it before DNS cutover. Never roll back a migration by deleting the database volume.

## 4. Backup and recovery drill

Use a dedicated bucket, an encrypted backup mount and a restricted operator account. Schedule backups before upgrades and at the agreed recovery interval. Disable deployments and pause all writers, including other replicas, for the entire snapshot. Run from the release directory with no concurrent deployments. The snapshot includes private student records and every object. Keep a separately encrypted off-host copy, the release SHA, and separate access to the secrets manager. Alert on job failures and test restoration regularly.

```bash
docker compose --env-file ~/platform/production.env stop api
bash snapshot.sh backup /encrypted/platform-20261222
docker compose --env-file ~/platform/production.env up -d --wait
```

If backup fails, restart the API after investigating and retry into a new directory. Use only a complete snapshot with a checksum manifest. For a drill use a different host or Compose project, a fresh database volume and a new private bucket. Set that destination's credentials before restoring. The script refuses a running API, existing public tables or a nonempty bucket. It checks the dump and file hashes, copies and verifies the objects, then restores PostgreSQL in one transaction.

```bash
docker compose --env-file ~/platform/production.env up -d --wait database
bash snapshot.sh restore /encrypted/platform-20261222
bash release.sh
```

Compare record counts, download representative lessons and assignment files, and verify user isolation. Keep the recovery instance private. Record actual recovery time and any lost work.

## 5. Launch checks

- Use an approved deck larger than 100 MB on staging R2. Interrupt and retry one part, test both sides of the 200 MiB limit and exhaust the course quota. Confirm expired uploads are reclaimed and unpublished or revoked downloads fail.
- Verify microphone permission, recording and private playback over HTTPS. Test manual feedback first. Use only approved sample audio for a paid transcription test.
- Agree on retention and deletion periods for recordings, transcripts, messages, reports and backups. Verify deletion procedures and alert delivery. The platform does not automatically expire submitted recordings.
- Confirm the production hostname, HTTPS health, login, storage access, backup restore and rollback before admitting users.
