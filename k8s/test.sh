#!/bin/sh
# Render tests for the Helm chart: lint, the rendered shape, and the values
# that must refuse to render. Needs helm only.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
CHART="$ROOT/k8s/chart"
VALUES="$ROOT/k8s/tests/values.yaml"
BUNDLE="$ROOT/deploy/hosted/registrations/transfer"
OUT=$(mktemp -d)
trap 'rm -rf "$OUT"' EXIT

render() {
    helm template fluent "$CHART" --namespace fluent-test --values "$VALUES" \
        --set-file "registrations.transfer.registration=$BUNDLE/registration.toml" "$@"
}

# A local bundle beside the registry one: its skill is rendered and mounted.
printf 'slug = "local_bundle"\n' >"$OUT/local.toml"
printf -- '---\nname: local-bundle\n---\n# Local\n' >"$OUT/SKILL.md"
local_bundle() {
    render --set-file "registrations.local_bundle.registration=$OUT/local.toml" \
        --set-file "registrations.local_bundle.skill=$OUT/SKILL.md" "$@"
}

fail() {
    echo "$1" >&2
    exit 1
}

helm lint "$CHART" --values "$VALUES" \
    --set-file "registrations.transfer.registration=$BUNDLE/registration.toml"

render >"$OUT/default.yaml"
grep -F 'image: ghcr.io/tx3-lang/tx3-fluent:sha-deadbee' "$OUT/default.yaml"
grep -F 'args: ["serve", "--http", "--config", "/etc/fluent/fluent.toml"]' "$OUT/default.yaml"
grep -Fx '  replicas: 1' "$OUT/default.yaml"
grep -Fx '    type: Recreate' "$OUT/default.yaml"
grep -Fx '      enableServiceLinks: false' "$OUT/default.yaml"
grep -Fx '        runAsUser: 1000' "$OUT/default.yaml"
grep -Fx '        fsGroup: 1000' "$OUT/default.yaml"
grep -Fx '            readOnlyRootFilesystem: true' "$OUT/default.yaml"
grep -Fx '                name: fluent-test' "$OUT/default.yaml"
grep -F -A1 'name: FLUENT_SERVER__LISTEN' "$OUT/default.yaml" | grep -F '"0.0.0.0:8080"'
grep -F -A1 'name: FLUENT_REGISTRATIONS__DIR' "$OUT/default.yaml" | grep -F '/etc/fluent/registrations'
grep -Fx '                path: registrations/transfer/registration.toml' "$OUT/default.yaml"
grep -Fx '  transfer.registration.toml: |' "$OUT/default.yaml"
grep -F 'slug = "transfer"' "$OUT/default.yaml"
# Deployments are selected, not configured in the bundle.
if grep -Fq '[deployment]' "$OUT/default.yaml"; then
    fail "a bundle rendered a [deployment] table"
fi
grep -F '[[selections]]' "$OUT/default.yaml"
# The registry bundle sets no skill: none is rendered or mounted.
if grep -Eq '^  [a-z0-9_]+\.SKILL\.md: \||path: registrations/.*/SKILL\.md' "$OUT/default.yaml"; then
    fail "a bundle without a skill rendered SKILL.md"
fi
grep -Fx '    helm.sh/resource-policy: keep' "$OUT/default.yaml"
grep -F 'checksum/config:' "$OUT/default.yaml"
if grep -Fq 'kind: Ingress' "$OUT/default.yaml"; then
    fail "the ingress rendered while disabled"
fi

render --set image.digest=sha256:0123 >"$OUT/digest.yaml"
grep -F 'image: ghcr.io/tx3-lang/tx3-fluent:sha-deadbee@sha256:0123' "$OUT/digest.yaml"

render --set ingress.enabled=true --set ingress.className=nginx \
    --set ingress.clusterIssuer=letsencrypt --set ingress.host=fluent.example.org \
    --set ingress.tlsSecretName=fluent-tls >"$OUT/ingress.yaml"
grep -Fx '  ingressClassName: nginx' "$OUT/ingress.yaml"
grep -Fx '    cert-manager.io/cluster-issuer: letsencrypt' "$OUT/ingress.yaml"
grep -Fx '    - host: fluent.example.org' "$OUT/ingress.yaml"
grep -Fx '      secretName: fluent-tls' "$OUT/ingress.yaml"

local_bundle >"$OUT/local.yaml"
grep -Fx '  local_bundle.SKILL.md: |' "$OUT/local.yaml"
grep -Fx '                path: registrations/local_bundle/SKILL.md' "$OUT/local.yaml"
grep -F 'name: local-bundle' "$OUT/local.yaml"
if grep -Fq 'transfer/SKILL.md' "$OUT/local.yaml"; then
    fail "the registry bundle mounted a skill"
fi

# The checksum follows the bundles: a changed skill must roll the pod.
printf -- '---\nname: local-bundle\n---\n# Changed\n' >"$OUT/SKILL.md"
local_bundle >"$OUT/changed.yaml"
if [ "$(grep -F 'checksum/config:' "$OUT/local.yaml")" = "$(grep -F 'checksum/config:' "$OUT/changed.yaml")" ]; then
    fail "a changed bundle did not change the config checksum"
fi

for invalid in image.tag=latest image.tag= config= existingSecret= \
    ingress.enabled=true; do
    if render --set-string "$invalid" >"$OUT/invalid.yaml" 2>&1; then
        fail "invalid configuration accepted: $invalid"
    fi
done

# --set-file applies after --set-string, so an empty bundle file is an empty
# file, not an empty string.
: >"$OUT/empty"
if render --set-file "registrations.transfer.registration=$OUT/empty" >"$OUT/invalid.yaml" 2>&1; then
    fail "a bundle without its registration rendered"
fi
if helm template fluent "$CHART" --values "$VALUES" >"$OUT/invalid.yaml" 2>&1; then
    fail "a release without bundles rendered"
fi
if render --set-string 'registrations.Bad.registration=x' >"$OUT/invalid.yaml" 2>&1; then
    fail "an invalid slug rendered"
fi

echo "chart tests passed"
