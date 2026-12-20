# 0197 - More AI providers: Vertex AI by gcloud, keyless local servers

- Status: accepted
- Date: 2026-12-20
- Decision makers: Oscar González (which providers; Vertex through
  `gcloud`), with the rest chosen by the implementer
- Amends: [0031](0031-ai-subsystem.md) — what
  `local_only` lets through.
- Protocol: unchanged (`kind` is already a string). Bridge: unchanged (the
  preset keys are strings).

## Context and problem statement

Settings → AI (ADR 0194) offered Anthropic, OpenAI, Ollama and "other". The
providers people actually use — Google's Gemini and Vertex AI, OpenRouter,
Mistral, Groq, DeepSeek, xAI, LM Studio — were reachable only by typing the
right address, and two of them did not fit at all: Gemini's compatible API
lives under `/v1beta/openai` (the client always appended `/v1`), and
Vertex AI takes no API key but a Google access token that expires in an
hour.

## Decision

1. **Presets over the OpenAI-compatible client** for the hosted services,
   each with its API root. The client appends `/v1` only when the base names
   no version; every base saved before keeps working.
2. **Vertex AI is its own kind, `vertex`**, on the same client, with the
   bearer minted by `gcloud auth print-access-token` (no shell, 15 s cap,
   reused 5 minutes — `gcloud` caches its own, and an account switch must
   not be ignored for long). Project and region travel in the address,
   which keeps the config schema and the wire unchanged; the dialog refuses
   to save while it still says `PROJECT-ID`.
   - **The token only goes to Google**: `vertex` builds only against
     `https://aiplatform.googleapis.com` or a regional
     `https://<region>-aiplatform.googleapis.com`, with no user info. It is
     the user's whole Google Cloud identity for an hour, not a scoped key,
     so a typed or pasted address must not be able to receive it.
3. **A keyless server on loopback** (LM Studio, llama.cpp, vLLM) is called
   with no `Authorization`, and counts as LOCAL for `local_only`. A remote
   server with no key is still refused before connecting. A loopback server
   that ASKS for a key is not local: it is usually a gateway to the cloud
   (LiteLLM, an `ssh -L` tunnel). "Local" here means "no remote endpoint
   configured", as for Ollama, not "inference proven on this device".
4. Providers that take no key read "needs no key" instead of "no key".

## Consequences

- Good: eight providers are one click; Vertex works with the login the user
  already has for Google Cloud, and nothing is stored.
- Bad: Vertex needs `gcloud` installed and logged in; on Windows the program
  is `gcloud.cmd` and is not found yet (`NORTE_GCLOUD` can point at it).
- Bad: on a shared machine another user can listen on a loopback port while
  the local server is down and receive prompts — the same exposure Ollama
  already has.
- Deferred: one shared loopback test for Ollama and the compatible client;
  no redirects followed from loopback; pinning the `secrets.age` encryption
  work factor.
