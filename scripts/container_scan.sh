#!/usr/bin/env bash
# shellcheck disable=SC2016
set -euo pipefail
mkdir -p artifacts/security artifacts/sbom
if ! command -v trivy >/dev/null 2>&1; then
  echo '{"ok":false,"reason":"trivy not installed"}' | tee artifacts/security/trivy-fs.json
  exit 1
fi

print_trivy_findings() {
  local report=$1
  if [[ ! -s "$report" ]]; then
    echo "Trivy report missing: $report" >&2
    return 0
  fi
  node -e '
    const fs = require("fs");
    const report = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
    const results = Array.isArray(report.Results) ? report.Results : [];
    let printed = 0;
    for (const result of results) {
      const target = result.Target || "unknown";
      for (const vuln of result.Vulnerabilities || []) {
        printed += 1;
        console.error(`${vuln.Severity} vuln ${vuln.VulnerabilityID} ${vuln.PkgName}@${vuln.InstalledVersion} -> ${vuln.FixedVersion || "unfixed"} (${target})`);
      }
      for (const secret of result.Secrets || []) {
        printed += 1;
        console.error(`${secret.Severity} secret ${secret.RuleID} ${secret.Title || ""} (${target}:${secret.StartLine || "?"})`);
      }
      for (const misconfig of result.Misconfigurations || []) {
        if (misconfig.Status && misconfig.Status !== "FAIL") continue;
        printed += 1;
        console.error(`${misconfig.Severity} misconfig ${misconfig.ID} ${misconfig.Title || ""} (${target})`);
      }
    }
    if (printed === 0) console.error(`Trivy reported no HIGH/CRITICAL findings in ${process.argv[1]}`);
  ' "$report"
}

bash scripts/harden_bcrypt_dockerfiles.sh apps/api/node_modules/bcrypt

set +e
trivy fs --scanners vuln,secret,misconfig --severity HIGH,CRITICAL --ignore-unfixed --ignorefile .trivyignore.yaml --exit-code 1 --format json --output artifacts/security/trivy-fs.json .
fs_status=$?
set -e
if [[ "$fs_status" -ne 0 ]]; then
  echo "Trivy filesystem scan failed with exit ${fs_status}" >&2
  print_trivy_findings artifacts/security/trivy-fs.json
  exit "$fs_status"
fi

if ! command -v docker >/dev/null 2>&1; then
  echo '{"ok":false,"reason":"docker not installed for production image scan"}' | tee artifacts/security/trivy-images.json
  exit 1
fi

images=(
  "schoolhub-api-security:ci apps/api/Dockerfile ."
  "schoolhub-web-security:ci apps/web/Dockerfile ."
  "schoolhub-worker-security:ci apps/worker/Dockerfile ."
)
summary='[]'
for item in "${images[@]}"; do
  read -r tag dockerfile context <<<"$item"
  docker build -t "$tag" -f "$dockerfile" "$context"
  safe_name=${tag//[:\/]/-}
  report="artifacts/security/trivy-image-${safe_name}.json"
  set +e
  trivy image --scanners vuln,secret,misconfig --severity HIGH,CRITICAL --ignore-unfixed --ignorefile .trivyignore.yaml --exit-code 1 --format json --output "$report" "$tag"
  image_status=$?
  set -e
  if [[ "$image_status" -ne 0 ]]; then
    echo "Trivy image scan failed for ${tag} with exit ${image_status}" >&2
    print_trivy_findings "$report"
    exit "$image_status"
  fi
  trivy image --format cyclonedx --output "artifacts/sbom/${safe_name}.cdx.json" "$tag"
  summary=$(node -e 'const current=JSON.parse(process.argv[1]); current.push({image:process.argv[2], trivy:`artifacts/security/trivy-image-${process.argv[3]}.json`, sbom:`artifacts/sbom/${process.argv[3]}.cdx.json`}); console.log(JSON.stringify(current));' "$summary" "$tag" "$safe_name")
done
node -e 'console.log(JSON.stringify({ok:true, images:JSON.parse(process.argv[1])}, null, 2))' "$summary" > artifacts/security/trivy-images.json
