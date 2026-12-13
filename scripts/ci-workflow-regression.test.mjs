import assert from "node:assert/strict";
import { execFile, execFileSync, spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { test } from "node:test";
import { promisify } from "node:util";

const root = new URL("../", import.meta.url);

// The frontend's check command can also run this file under node:test.
function yaml(path) {
  const input = readFileSync(path, "utf8");
  if (globalThis.Bun) return Bun.YAML.parse(input);
  return JSON.parse(execFileSync("bun", ["-e", "console.log(JSON.stringify(Bun.YAML.parse(await Bun.stdin.text())))"], { input }));
}
const workflow = yaml(process.env.CI_WORKFLOW_PATH ?? new URL(".github/workflows/ci.yml", root));
const dockerJob = workflow.jobs["docker-test"];

function command(name) {
  const step = dockerJob.steps.find(step => step.name === name);
  assert.ok(step?.run, "Missing run command for " + name);
  return step.run;
}
function shell(program) {
  return spawnSync("bash", ["-e", "-o", "pipefail", "-c", program], { cwd: root, encoding: "utf8", timeout: 2000 });
}

test("CI can load the same integration image Compose will start without building or pulling", () => {
  const images = dockerJob.steps.filter(step => step.with?.load);
  assert.equal(images.length, 1);
  const files = dockerJob.env.COMPOSE_FILE.split(":");
  const services = files.map(file => yaml(new URL(file, root)).services.integration);
  const integration = Object.assign({}, ...services);
  assert.equal(images[0].with.tags, integration.image);
  assert.equal(integration.pull_policy, "never");
  const start = command("Start integration container");
  assert.match(start, /--no-build/);
  assert.match(start, /--pull never/);
  assert.match(start, /--wait --wait-timeout 120/);
});

test("unhealthy startup fails rather than falling through a polling loop", () => {
  const start = command("Start integration container");
  assert.equal(shell(`docker() { echo healthy; return 0; }\n${start}`).status, 0);
  assert.equal(shell(`docker() { return 1; }\n${start}`).status, 1);
});

for (const [actual, success] of [["sha256:expected", true], ["sha256:wrong", false]]) {
  test(`image identity ${success ? "accepts" : "rejects"} ${actual}`, () => {
    const tag = dockerJob.steps.find(step => step.with?.load).with.tags;
    const docker = `docker() {
      case "$1 $2" in
        "image inspect") [[ "$3" == "${tag}" ]] && echo sha256:expected ;;
        "compose ps") echo integration-id ;;
        "inspect integration-id") echo '${actual}' ;;
        *) return 1 ;;
      esac
    }`;
    const result = shell(`${docker}\n${command("Verify integration image identity")}`);
    assert.equal(result.status, success ? 0 : 1, result.stderr);
  });
}

test("HTTP smoke checks reject an unready app, failed API and missing assets", async () => {
  const routes = new Map([
    ["/health", ["application/json", '{"status":"healthy"}']],
    ["/ready", ["application/json", '{"status":"ready"}']],
    ["/openapi.json", ["application/json", '{"openapi":"3.1.0"}']],
    ["/api/v1/settings", ["application/json", '{"currency":"USD"}']],
    ["/api/v1/settings/check-ffmpeg", ["application/json", '{"installed":true}']],
    ["/", ["text/html", '<script src="/assets/app.js"></script>']],
    ["/assets/app.js", ["text/javascript", ""]],
    ["/gcode-viewer/", ["text/html", '<link href="css/prettygcode.css">']],
    ["/gcode-viewer/css/prettygcode.css", ["text/css", ""]],
  ]);
  let failing;
  let disconnected;
  const server = createServer((request, response) => {
    if (request.url === disconnected) return request.socket.destroy();
    const [type, body] = routes.get(request.url) ?? ["text/plain", ""];
    const status = request.url === failing ? 503 : routes.has(request.url) ? 200 : 404;
    response.writeHead(status, { "content-type": type, connection: "close" }).end(body);
  });
  await new Promise((resolve, reject) => server.once("error", reject).listen(0, "127.0.0.1", resolve));
  try {
    const env = { ...process.env, LAYERCOVE_URL: `http://127.0.0.1:${server.address().port}` };
    const run = () => promisify(execFile)("bash", ["-ec", command("Test integration endpoints")], { cwd: root, env, timeout: 10000 });
    await run();
    disconnected = "/ready";
    await assert.rejects(run(), error => error.stderr.includes("/ready"), "network error names endpoint");
    disconnected = undefined;
    const valid = routes.get("/openapi.json");
    routes.set("/openapi.json", ["application/json", "{"]);
    await assert.rejects(run(), error => error.stderr.includes("/openapi.json"), "invalid JSON names endpoint");
    routes.set("/openapi.json", valid);
    for (failing of routes.keys()) {
      await assert.rejects(run(), error => error.code === 1, failing);
    }
  } finally {
    server.close();
  }
});

test("Compose logs remain available on failure and teardown is unconditional", () => {
  const logs = dockerJob.steps.find(step => step.name === "Show logs on failure");
  const cleanup = dockerJob.steps.find(step => step.name === "Cleanup");
  assert.equal(logs.if, "failure()");
  assert.equal(cleanup.if, "always()");
  assert.equal(logs.run, "docker compose logs");
  assert.equal(cleanup.run, "docker compose down -v --remove-orphans");
});
