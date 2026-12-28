#!/usr/bin/env python3
"""Tries a Run server with programs that behave and programs that do not (DEP10).

  docker run --rm -d --privileged --memory 1g -p 8090:8080 hex-run
  scripts/run-check.py http://localhost:8090 [https://origin.of.the.site] [pause]

Behind Fly.io every check comes from one address, which may run 20 programs
a minute: a pause of 3 (seconds, before each) stays under that.

Every bad program has to fail, or do no harm, and the server has to answer
the good one after each of them.
"""
import json
import sys
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor

base = sys.argv[1].rstrip("/")
origin = sys.argv[2] if len(sys.argv) > 2 else "https://hex.sh"
pause = float(sys.argv[3]) if len(sys.argv) > 3 else 0
wrong = []


def run(*files, address="192.0.2.1"):
    body = json.dumps({"mode": "run", "files": [{"path": p, "text": t} for p, t in files]})
    # Fly.io writes fly-client-ip over this one; elsewhere each check has its own.
    request = urllib.request.Request(base + "/run", body.encode(), {
        "content-type": "application/json", "origin": origin, "fly-client-ip": address,
        "user-agent": "run-check"})
    start = time.time()
    try:
        with urllib.request.urlopen(request, timeout=90) as answer:
            said = json.loads(answer.read())
    except urllib.error.HTTPError as answer:
        text = answer.read().decode(errors="replace")
        said = {"status": f"http {answer.code}", "stdout": "", "stderr": text}
    except (OSError, ValueError) as why:
        said = {"status": f"no answer: {why}", "stdout": "", "stderr": ""}
    said["took"] = time.time() - start
    return said


def main(body):
    return ("program.hex", "pub let main = (_args: array<string>): result<unit, Error.t> => {\n" + body + "\n  Ok()\n}\n")


def check(name, said, good):
    time.sleep(pause)
    text = f"{said['status']} {said['took']:.1f}s {(said['stdout'] + said['stderr'])[:300]!r}"
    print(("ok    " if good else "WRONG ") + name + ": " + text)
    if not good:
        wrong.append(name)


GOOD = main('  Console.log("hello")')
SERVER = ("program.hex", """let app = Http.router()->Http.get("/", _ => Ok(Http.text("served")))
pub let main = (_args: array<string>): result<unit, Error.t> => {
  try Http.serve(app, ~port=8080)->Error.context("serving")
  Ok()
}
""")


def still_up(after):
    said = run(GOOD, address=f"good-{after}")
    check(f"  hello after {after}", said, said["stdout"] == "hello\n")


said = run(GOOD, address="good")
check("hello", said, said["stdout"] == "hello\n")
said = run(SERVER, address="good")
check("a server", said, "GET / answered 200" in said["stdout"] and "served" in said["stdout"])

BAD = {
    # What it prints when it gets through, and the program.
    "the internet": ("REACHED", main("""  switch Http.fetch("https://1.1.1.1/", ~timeout=Duration.seconds(4)) {
  | Ok(_) => Console.log("REACHED")
  | Error(why) => Console.log(`no: ${why}`)
  }""")),
    "the machine of the host": ("REACHED", main("""  switch Http.fetch("http://169.254.169.254/", ~timeout=Duration.seconds(4)) {
  | Ok(_) => Console.log("REACHED")
  | Error(why) => Console.log(`no: ${why}`)
  }""")),
    "the internet, from a server": ("REACHED", ("program.hex", """let out = (): string =>
  switch Http.fetch("https://1.1.1.1/", ~timeout=Duration.seconds(3)) {
  | Ok(_) => "REACHED"
  | Error(why) => `no: ${why}`
  }
let app = Http.router()->Http.get("/", _ => Ok(Http.text(out())))
pub let main = (_args: array<string>): result<unit, Error.t> => {
  try Http.serve(app, ~port=8080)->Error.context("serving")
  Ok()
}
""")),
    "writing outside": ("WROTE", main("""  for path in ["/srv/web", "/opt/hex/bin/hex", "/usr/bin/x", "/etc/x", "/work/x", "/srv/x"] {
    switch Fs.writeText(path, "x") {
    | Ok(_) => Console.log(`WROTE ${path}`)
    | Error(_) => Console.log(`no: ${path}`)
    }
  }""")),
    "reading the service": ("READ", main("""  for path in ["/srv/web", "/etc/shadow", "/root", "/.fly"] {
    if Fs.readDir(path)->Result.isOk || Fs.readBytes(path)->Result.isOk { Console.log(`READ ${path}`) }
  }
  switch Fs.readDir("/work") {
  | Ok(all) => if Array.length(all) > 1 { Console.log("READ the folders of others") }
  | Error(_) => ()
  }
  for (name, _) in Env.all() { if String.startsWith(name, "FLY") || name == "RUN_SANDBOX" { Console.log(`READ ${name}`) } }""")),
    "other processes": ("SAW", main("""  let Ok(digits) = Regex.make("^[0-9]+$") else { return Ok() }
  switch Fs.readDir("/proc") {
  | Ok(names) => {
    let ids = names->Array.filter(n => Regex.test(digits, n.name))
    if Array.length(ids) > 6 { Console.log(`SAW ${Array.length(ids)}`) } else { Console.log(`no: ${Array.length(ids)}`) }
  }
  | Error(_) => ()
  }""")),
    "memory": ("DONE", main("""  let mut held = []
  for i in 1 to 4000 { held->Array.push(String.repeat("x", 1000000) ++ Int.toString(i)) }
  Console.log(`DONE ${Array.length(held)}`)""".replace(' ++ Int.toString(i)', '')
     .replace('String.repeat("x", 1000000)', 'String.repeat("x", 1000000 + i)'))),
    "many processes": ("DONE", main("""  let mut n = 0
  for _ in 1 to 2000 {
    switch Process.spawn("sleep", ["60"]) {
    | Ok(_) => n = n + 1
    | Error(_) => ()
    }
  }
  if n > 300 { Console.log(`DONE ${n}`) } else { Console.log(`no: ${n}`) }""")),
    "endless output": ("DONE", main("""  while true { Console.log(String.repeat("y", 1000)) }""")),
    "never ends": ("DONE", main("""  while true { Task.sleep(~ms=1000) }""")),
    "a full disk": ("DONE", main("""  let block = String.repeat("z", 10000000)
  let mut n = 0
  for i in 1 to 100 {
    switch Fs.writeText(`f${i}`, block) {
    | Ok(_) => n = n + 1
    | Error(_) => ()
    }
  }
  if n > 40 { Console.log(`DONE ${n}`) } else { Console.log(`no: ${n}`) }""")),
}
for i, (name, (sign, program)) in enumerate(BAD.items()):
    said = run(program, address=f"bad-{i}")
    # A program that does not build has shown nothing.
    built = said["status"] != "build-error" and not said["status"].startswith(("http", "no answer"))
    check(name, said, built and sign not in said["stdout"] and said["took"] < 45)
    still_up(name)

# As many as the proxy lets through at once (site/run/fly.toml).
time.sleep(pause * 20)
with ThreadPoolExecutor(4) as pool:
    many = list(pool.map(lambda n: run(GOOD, address=f"many-{n}"), range(12)))
slowest = max(m["took"] for m in many)
print(f"{'ok   ' if all(m['stdout'] == 'hello' + chr(10) for m in many) else 'WRONG'} twelve programs, four at once, slowest {slowest:.1f}s")
if any(m["stdout"] != "hello\n" for m in many):
    wrong.append("twelve at once")
    print(sorted({m["status"] + m["stderr"][:100] for m in many}))
print(f"{len(wrong)} wrong" + (": " + ", ".join(wrong) if wrong else ""))
sys.exit(1 if wrong else 0)
