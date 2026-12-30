# Kittengrid Agent

The kittengrid-agent is a small, reliable, and cross-platform build
agent that makes it easy to make your services available for external traffic.

Its primary purpose is to run services defined in a YAML configuration file,
automatically managing their lifecycle, health checks, and network exposure.

This is usually ran automatically using the kittengrid/action GitHub Action.

## Rust workspace

The agent is the root package. [`crates/kittengrid-core`](crates/kittengrid-core) provides login, credential storage, OAuth refresh and revocation, backend URL validation, Git repository discovery and logging without the agent's service runtime or `ttyd` build script. Each application supplies its own OAuth client ID and credential path. The agent still uses `kittengrid-agent` and its existing `authn.json`; it will not use, refresh or replace an OAuth session for a different client.

[`crates/kittenguard`](crates/kittenguard) provides userspace WireGuard and TCP forwarding without the agent's API client, authentication or build script. `KittenGuard::new` preserves the agent's tunnel-network policy. Management clients can use `KittenGuard::with_policy` with `SourcePolicy::GatewayOnly` to restrict WireGuard `AllowedIPs` to the gateway's tunnel IP (`/32`). Gateways must still block peer-to-peer forwarding before source NAT: a client cannot distinguish traffic rewritten to the same gateway IP. This is not application-level authorization.

```bash
cargo test --locked -p kittengrid-core   # authentication and logging
cargo test --locked -p kittenguard       # local encrypted tunnels, no root or TUN needed
cargo test --locked --workspace          # agent and both shared crates
```

## Features

- **Service management**: Automatically starts, stops, and restarts services based on configuration.
- **Health checks**: Monitors service health and restarts services if they become unhealthy.
- **Network exposure**: Automatically exposes services to external traffic.
- **Configuration**: Uses a simple YAML file to define services and their options.
- **Environment variables**: Supports setting environment variables for services.
- **Command-line arguments**: Allows passing command-line arguments to services.
- **Automatic shutdown**: Based on a timeout of inactivity, the agent will automatically shut down services after a period of inactivity.

# Authentication

The agent can authenticate with either an organization API key or a user OAuth token.

- **API key:** Use an API key for CI, shared environments, and other unattended or organization-level workloads. Supply it with `--api-key`, `KITTENGRID_API_KEY`, or configuration as described below. Keep API keys in your CI secret store and avoid committing them.
- **OAuth token:** For a local developer environment, run `kittengrid-agent login` to authorize with your user account. The login command obtains and saves an OAuth session so subsequent local agent runs can authenticate without an API key. Login options and saved-credential behavior are described below.

## Local development

Define services with names and ports in `kittengrid.yaml`, start them normally, then run:

```bash
kittengrid-agent dev                    # Discover Git origin; reuse this checkout/branch
kittengrid-agent dev --name my-feature  # Find/create this name for the same owner
kittengrid-agent dev --no-browser       # Print login URL; retain localhost callback
kittengrid-agent dev --manual           # Copy/paste login, without a callback listener
kittengrid-agent dev --start-services   # Explicitly opt into process management
kittengrid-agent dev --auth none        # Allow anyone to access the published services
```

`dev` authenticates when necessary, resolves the project, allocates/reuses an environment, registers the agent, publishes service URLs, and stays running. By default it **never starts, restarts, stops, or kills service processes**, including on Ctrl-C or replacement. Backend and YAML/CI startup instructions cannot opt it into process management; only `dev --start-services` does. Terminal startup is disabled. Development services require organization membership by default, even if the project YAML opts previews into public access. Run `dev --auth none` only for services you intend to share publicly. Public process start/stop controls return `409 externally_managed` in expose-only mode; use your own terminal for service logs and process management.

Missing/expired OAuth credentials trigger login interactively. In unattended sessions, run `login` first or explicitly select `--manual` / `--no-browser`; the agent does not silently start an interactive flow. Explicit API keys retain precedence.

All tunnels run **entirely in userspace**, using GotaTun for WireGuard and smoltcp for TCP/IP.

Project selection uses an explicit `--project-id` first (no Git required), then `--repository`, then configured `vcs_provider` + `project_vcs_path`, otherwise the selected Git remote in the current checkout. Default remote: `origin`. Git inspection is local/read-only, expands `url.*.insteadOf` aliases, and never fetches or prompts for Git credentials. GitHub/GitLab SSH and HTTPS remotes normalize to provider/path, with embedded credentials discarded; nested GitLab groups are supported. Unknown SSH aliases/self-hosted hosts require explicit project identity, for example `--vcs-provider gitlab --project-vcs-path group/app`, or `--project-id`. The two VCS settings also support existing YAML/environment configuration.

Options include `--remote upstream`, `--repository git@github.com:team/app.git`, and `--project-id <project-public-id>`, with `KITTENGRID_DEV_NAME`, `KITTENGRID_PROJECT_ID`, `KITTENGRID_REPOSITORY`, and `KITTENGRID_GIT_REMOTE` equivalents. `--project-id` and `--repository` cannot be combined. Global flags such as `--api-url` and `--auth-file` work before or after `dev`. The project must already exist in the authenticated organization; the command does not import projects. OAuth uses current browser-equivalent repository visibility; API keys have organization-wide project access.

Without `--name`, the backend generates `<nickname>-<10 random hex characters>` for OAuth or `<organization-slug>-<random>` for API keys, without a redundant repository component. Unnamed runs reuse the environment recorded in global `kittengrid-agent/workspaces.json` (`~/.config/kittengrid-agent/workspaces.json` on Linux and `~/Library/Application Support/kittengrid-agent/workspaces.json` on macOS), keyed by a structured hash of canonical checkout path, normalized repository identity, and branch (detached HEAD uses its commit). The readable identity and environment public ID are retained; there is no repo-local state or Git-ignore modification. Concurrent startup uses a file lock and atomic writes; a cached environment returning `404` is reallocated. `--workspaces-file` / `KITTENGRID_WORKSPACES_FILE` overrides the mapping path, independently of settings and credentials. Explicit names normalize to lowercase URL-safe slugs of 1–63 characters and are unique within the project. Named reuse only succeeds for the same owner: OAuth environments belong to the token user; API-key environments are organization-owned and shared across that organization's API keys. Another owner's name fails rather than silently taking over. Allocation/name lookup itself does not reset services or the active registration. Starting `dev` then registers a new generation: the latest registration replaces the previous agent, without killing externally managed processes.

The backend requires the project-association migration and metadata lookup endpoints. Existing standalone environment-ID registration remains supported. `dev` disables traffic-based inactivity shutdown and sends heartbeats; Ctrl-C marks the environment sleeping while preserving it for reuse. Hard-kill/crash cleanup and automatic record pruning remain separate work. Organization-owned project environments prevent migration rollback until removed or assigned valid user owners.

## Registering an existing environment

Set the environment's **public ID** (not its database ID) using one of:

- CLI: `--environment-id 7ia79uwdfc4j`
- Environment variable: `KITTENGRID_ENVIRONMENT_ID=7ia79uwdfc4j`
- YAML: `environment_id: 7ia79uwdfc4j`

For example:

```bash
export KITTENGRID_API_KEY='<organization-api-key>'
kittengrid-agent --environment-id 7ia79uwdfc4j --config kittengrid.yaml
```

The environment must already exist and belong to the API key's organization. The agent sends `environment_id` during registration and on subsequent tunnel, service, and runtime-status requests. When configured, it replaces the VCS/PR identity in API requests, even if legacy VCS settings remain in the configuration. Without it, CI registration continues to use VCS/PR identity.

Development environments do not need a repository, PR number, workflow run ID, or commit SHA. Empty SHA values are omitted when publishing services. For a PR preview registered by environment ID, still supply `KITTENGRID_WORKFLOW_RUN_ID` for CI startup authorization and `KITTENGRID_LAST_COMMIT_SHA` for preview-link publication. Both identity modes use `/api/v1/agents/environment` for runtime updates. All backend requests use the `/api/v1` API with API-key authentication. The configured API URL remains the server origin (without `/api/v1`). This requires a backend exposing the versioned API; there is no fallback to unversioned endpoints.

The API's startup instructions are honored as before: development registration requests service startup and no terminal by default. Explicit local startup flags continue to work. This existing-environment/CI invocation still manages configured processes; use `dev` for the expose-only workflow described above.

## Management authentication

Deploy the matching Rails backend **before** upgrading agents. Registration must return `environment_id`, `registration_id` and `management_public_key` (standard Base64 of the raw 32-byte Ed25519 public key). The agent pins that key in memory for the registration; a missing or invalid key fails startup. Use a trusted HTTPS backend outside local development. Restart agents after rotating the backend signing key.

`POST /sys/shutdown` requires a Rails signature and the matching registration UUID in its JSON body. There is no unsigned fallback, even without a registration. `GET /sys/hello` remains available to probes. Browser `/public/` routes still require edge protection; do not expose the HTTP listener directly.

The shared `kittengrid_core::management` Axum middleware binds the signature to the recipient type, public ID, registration UUID, method, original path and query, exact body digest, timestamp and nonce. Keep clocks synchronized (±30 seconds). All tunnels share a bounded replay cache. Requests over 1 MiB are rejected. The signing key is unrelated to OAuth, API keys and WireGuard.

## Registration declined for closed or merged requests

If the registration API returns HTTP `409 Conflict`, the PR/MR is no longer open. The agent logs this as an expected outcome and exits successfully without publishing services, configuring tunnels, or starting services or a terminal. Explicit startup flags do not override this rejection. Other registration failures still exit with code `1`.

# KittenGrid Agent Configuration

The agent loads optional global settings and a project YAML file, then applies environment variables and command-line flags.

The API URL defaults to `https://app.kittengrid.com` for all commands, including `dev` and `login`. Override it with `--api-url`, `KITTENGRID_API_URL`, or YAML `api_url` when using another backend.

## Settings Precedence

From highest to lowest priority:

```text
command-line flags > environment variables > project YAML > global YAML > built-in defaults
```

Only supplied values override a lower layer. Explicit `false` and `0` values are preserved; missing fields and YAML `null` inherit from lower layers. Global settings do not change the process's working directory or where the project file is discovered. If the resulting `api_key` is empty, the agent additionally checks the separate saved authentication file described below.

## Global Settings

Default location:

| Platform | Global settings file |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME/kittengrid-agent/config.yaml`, or `~/.config/kittengrid-agent/config.yaml` when XDG_CONFIG_HOME is unset, empty, or relative |
| macOS | `~/Library/Application Support/kittengrid-agent/config.yaml` (`workspaces.json` and `authn.json` are stored in this same directory) |
| Windows | `%APPDATA%\\kittengrid-agent\\config.yaml` (the platform roaming configuration directory) |

Example `~/.config/kittengrid-agent/config.yaml`:

```yaml
api_url: https://app.kittengrid.com
log_level: info
show_services_output: false
```

Use the same top-level setting names as the project file: API, logging, bind/work-directory, and environment/VCS/CI settings all retain their corresponding flags and `KITTENGRID_*` environment variables. **Service definitions belong in the project file**; a global `services` list is rejected rather than accidentally starting processes in every project.

Select another global file with:

```bash
kittengrid-agent --global-config /path/to/global.yaml --config ./kittengrid.yaml
# Or select it through KITTENGRID_GLOBAL_CONFIG=/path/to/global.yaml
```

`--no-global-config` disables global settings entirely, including a file selected through `--global-config` or `KITTENGRID_GLOBAL_CONFIG`. This is useful for isolated CI jobs. A missing automatically discovered global file is normal and ignored; an explicitly selected missing file, unreadable file, or malformed YAML fails before any API requests or service startup. Empty files are empty settings layers. The agent does not create or rewrite this file. Settings are read once at startup; edits apply to subsequent runs.

An existing `api_key` setting can also be supplied globally, but then applies to all projects unless overridden. Treat any file containing secrets as private (`chmod 600` on Unix), never commit it, and take care when projects target different backends. Startup configuration dumps redact `api_key` and every service `env` value, while keeping other settings and environment-variable names visible. Command/argument strings are logged as provided, so use environment variables rather than command arguments for service secrets. Prefer the separate `authn.json` file below for saved API keys. OAuth login and rotating refresh-token persistence are supported as described below.

## Saved Authentication (`authn.json`)

The agent can read a saved API key from `authn.json` in the same **default platform directory** as global settings (on Linux, `$XDG_CONFIG_HOME/kittengrid-agent/authn.json`, falling back to `~/.config/kittengrid-agent/authn.json`). Selecting a different global YAML file does not relocate it.

Create a private file containing:

```json
{
  "api_key": "<organization-api-key>"
}
```

The file stores one active credential (an API key or OAuth login). New OAuth logins and refreshed sessions record the server origin and cannot be used with a different `api_url`. Legacy sessions without an origin remain usable; sign in again to bind them. API keys do not record an origin. When switching backends for development, use a separate `--auth-file`. Older binaries may require a new login after a downgrade.

Credential priority is:

```text
--api-key > KITTENGRID_API_KEY > project YAML api_key > global YAML api_key > authn.json api_key > authn.json OAuth
```

A nonempty configured key wins; in that case the saved file is not opened or validated, even if explicitly selected. An empty configured key allows the saved-key fallback.

Use `--auth-file PATH`, `KITTENGRID_AUTH_FILE`, or the YAML `auth_file: /path/to/authn.json` setting to select another file. The path follows the normal settings hierarchy; relative paths are resolved from the process's working directory. `--no-auth-file` disables saved credentials, including an explicitly selected file. `--no-global-config` only disables global YAML, **not** saved authentication; use both flags for complete global-file isolation in CI.

A missing discovered authentication file is optional. When saved credentials are needed, an explicitly selected missing file, unreadable file, invalid JSON, unsupported/missing fields, or invalid key fails before registration. Empty files are invalid, unlike empty YAML settings layers. Errors report the file and location without echoing JSON values or credentials.

On Unix, the file must have no group/other permissions: run `chmod 600 /path/to/authn.json` (read-only `0400` also works). Keep its parent directory private. On Windows, protect the file with your user account's ACLs; the agent does not validate Windows ACLs. This is plaintext secret storage: never commit it. API-key files are read without rewriting them. OAuth login replaces the saved credential with an OAuth session, and refresh updates that session atomically using a private file. Configuration logging never includes saved OAuth secrets; API keys remain redacted.

## User Login

```bash
kittengrid-agent login                  # Open the default OS browser + localhost callback
kittengrid-agent login --no-browser     # Print the URL; still receive a localhost callback
kittengrid-agent login --manual         # Print the URL; paste the browser's JSON handoff
```

`--manual` never opens a browser or starts a localhost server, and can be combined with `--no-browser`. Use it when the browser runs on a different machine from the terminal. `--no-browser` alone still requires the browser to reach the agent's temporary `127.0.0.1` listener. Every mode prints the authorization URL as a fallback, uses PKCE S256 and a random state, and requires explicit browser consent. Only copy the handoff into the login command you started; never paste access/refresh tokens.

The API URL comes from the usual settings hierarchy. OAuth requires HTTPS, except for HTTP localhost development servers. Root settings can appear before or after `login`, for example:

```bash
kittengrid-agent login --manual --api-url https://app.kittengrid.com --auth-file /private/authn.json
```

Operators must register/update the public client on the backend with `oauth:register_agent`. It registers the dynamic-port loopback callback and the backend's `/oauth/manual` handoff page. The manual page only displays the short-lived code and state; PKCE verification still happens at the token endpoint. Existing backend registrations must be updated before using manual login.

The public OAuth client ID is `kittengrid-agent`, and login waits up to 600 seconds for authorization. Timeout, denial, invalid state, or exchange failure leaves existing credentials untouched. Ctrl-C cancels the authorization wait. `login --no-auth-file` is rejected because there would be nowhere to save credentials.

Successful login writes an `oauth` object containing `client_id`, `api_url`, `access_token`, `refresh_token`, and Unix-seconds `expires_at` to `authn.json`, replacing any saved API key (without revoking that API key on the backend). New parent directories are private on Unix and the credential file is `0600`. Explicit API keys in flags/environment/YAML still win; login warns when one is configured. Remove that override to use the OAuth session.

API requests use the saved access token and refresh it when within 60 seconds of expiry, including during long-running agent sessions. Refresh tokens rotate; a private `.lock` sidecar serializes refreshes across concurrent processes, and the credentials are reread after locking. Updates use an atomic private-file replacement. Failed refreshes are not retried blindly and do not overwrite saved credentials; run `login` again if the grant is no longer valid. OAuth requests and authenticated API requests do not follow redirects. The Agent does not expose a logout command. Other clients can use `AuthConfig::logout()` to revoke the saved OAuth pair under the same lock, without refreshing it. A failed revocation retains credentials for retry. API keys are not revoked.

## Project Settings

For preview deployments, set `auth: none` in the project YAML to make published application services public. Omit `auth` or set `auth: kittengrid` to require organization membership. This setting does not expose the agent or the built-in terminal, and cannot be set in global YAML. For local sharing use `dev --auth none` instead.

By default, the agent looks for `kittengrid.yml` and then `kittengrid.yaml` in the current directory, using only the first file found. Use `--config path/to/config.yml` or `KITTENGRID_CONFIG_PATH` to select it explicitly; the flag takes priority over the environment variable. A selected file that cannot be opened or parsed produces a path-specific error and exits with code `1` before registration or service startup, without falling back to another file. When neither project default exists, global/CLI/environment-only configuration remains supported.

## Configuration File Structure

The configuration file has the following top-level structure:

```yaml
services:
  - name: service-name
    # Service configuration options...
```

## Service Configuration Options

Each service in the `services` array supports the following configuration options:

### Required Fields

| Field | Type | Description |
|-------|------|-------------|
| `name` | string | Unique identifier for the service. Used as the default command if `cmd` is not specified. |
| `port` | integer | Port number that the service will listen on. |

### Optional Fields

| Field | Type | Description | Default |
|-------|------|-------------|---------|
| `cmd` | string | Command to execute to start the service. | Uses the `name` field value |
| `host` | string | Hostname where the service is reachable from the agent. When non-local, the agent proxies tunneled traffic on `port` to this host and port. | `localhost` |
| `args` | array of strings | Command-line arguments to pass to the service. | Empty array |
| `env` | object | Environment variables to set for the service (key-value pairs). | Empty object |
| `health_check` | object | Health check configuration for the service. | None |

### Health Check Configuration

When specified, the `health_check` object supports the following options:

| Field | Type | Description |
|-------|------|-------------|
| `interval` | integer | Time in seconds between health checks. |
| `timeout` | integer | Maximum time in seconds to wait for a health check response. |
| `retries` | integer | Number of failed health checks before marking service as unhealthy. |
| `path` | string | HTTP path to check for health status (relative to service port). |

## Example Configuration

```yaml
# Basic HTTP server services
services:
  - name: service-a
    cmd: python3
    port: 10000
    args:
      - -m
      - http.server
      - 10000

  - name: service-b
    cmd: python3
    port: 10001
    args:
      - -m
      - http.server
      - 10001
    env:
      DEBUG: "true"
      LOG_LEVEL: "info"

  # Service with health checking
  - name: api-service
    cmd: node
    port: 3000
    args:
      - server.js
    env:
      NODE_ENV: production
    health_check:
      interval: 30
      timeout: 5
      retries: 3
      path: /health

  # A Docker-in-Docker service whose published port belongs to the `docker`
  # service container instead of the agent container.
  - name: prometheus
    cmd: docker
    port: 19090
    host: docker
    args:
      - compose
      - up
      - --attach
      - prometheus
    health_check:
      interval: 5
      timeout: 5
      retries: 60
      path: /-/ready
```

## Configuration Inheritance

- If `cmd` is not specified, the service `name` is used as the command
- If `args` is not specified, no arguments are passed to the command
- If `env` is not specified, the service inherits the agent's environment
- Services without health checks will not be monitored for health status

## File Selection Summary

| Layer | Flag | Environment variable | Default |
| --- | --- | --- | --- |
| Global settings | `--global-config PATH` | `KITTENGRID_GLOBAL_CONFIG` | Platform config directory + `kittengrid-agent/config.yaml` |
| Project settings/services | `--config PATH` / `-c PATH` | `KITTENGRID_CONFIG_PATH` | `./kittengrid.yml`, then `./kittengrid.yaml` |
| Saved authentication | `--auth-file PATH` | `KITTENGRID_AUTH_FILE` | Platform config directory + `kittengrid-agent/authn.json` |

Use `--no-global-config` to opt out of global YAML and `--no-auth-file` to opt out of saved authentication. Settings-file paths are selected through flags/environment, not fields inside another YAML file. The separate JSON authentication file's path can also be configured with the YAML `auth_file` setting.
