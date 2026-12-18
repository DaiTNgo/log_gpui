#!/usr/bin/env python3
"""Writes the sample logs the README screenshots were taken from.

    python3 scripts/make_demo_logs.py [OUT_DIR]      (default: ./demo-logs)

Produces checkout.log (one file, 701 lines) and the same lines split by service
into gateway.log, payments.log and worker.log, so a Log Space of the three shows
the SOURCE column. The story: the payment provider times out around 09:16:28,
the circuit opens, orders pile up in PENDING_PAYMENT, then it recovers.
All names, ids and amounts are made up. The output is deterministic (fixed seed).
"""
import datetime
import pathlib
import random
import sys

out = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "demo-logs")
out.mkdir(parents=True, exist_ok=True)
random.seed(7)
t = datetime.datetime(2026, 12, 18, 9, 14, 0, 120000)

MODS = ["api.gateway", "orders.service", "payments.client", "inventory.sync",
        "auth.session", "worker.queue", "db.pool"]
OK = {
    "api.gateway": ["GET /v1/cart 200 in {n}ms", "POST /v1/checkout 202 in {n}ms",
                    "GET /v1/products?page={p} 200 in {n}ms", "route cache hit ratio=0.{p}{p}"],
    "orders.service": ["order #{o} created for user u_{u}", "order #{o} total=${d}.{p}0 items={p}",
                       "order #{o} moved to PAID", "order #{o} reserved stock"],
    "payments.client": ["charge request order=#{o} amount=${d}.{p}0",
                        "charge ok order=#{o} txn=tx_{o}a{u}", "3ds challenge skipped order=#{o}"],
    "inventory.sync": ["synced {n} SKUs from warehouse-eu", "delta applied sku=SK-{u} qty=-{p}",
                       "cache refreshed in {n}ms"],
    "auth.session": ["session refreshed user=u_{u}", "token issued user=u_{u} ttl=3600s",
                     "login ok user=u_{u} ip=10.0.{p}.{u}"],
    "worker.queue": ["job email.receipt picked id=j{o}", "job email.receipt done id=j{o} in {n}ms",
                     "queue depth={n}"],
    "db.pool": ["pool size=16 active={p} idle={q}",
                "slow query 120ms: SELECT * FROM orders WHERE user_id=u_{u}", "checkpoint complete"],
}
lines = []


def emit(level, mod, msg):
    lines.append(f"{t:%Y-%m-%d %H:%M:%S}.{t.microsecond // 1000:03d} {level:<5} {mod:<16} {msg}")


def fmt(s):
    return s.format(n=random.randint(3, 480), p=random.randint(1, 9), q=random.randint(1, 9),
                    o=random.randint(48000, 48999), u=random.randint(100, 999), d=random.randint(9, 240))


for i in range(700):
    t += datetime.timedelta(milliseconds=random.randint(20, 900))
    if 330 <= i < 420:  # the payment provider degrades
        m = random.choice(["payments.client", "payments.client", "orders.service",
                           "db.pool", "api.gateway", "worker.queue"])
        r = random.random()
        if m == "payments.client":
            if r < .5:
                emit("WARN", m, fmt("charge timeout after 5000ms order=#{o} attempt=%d/3" % random.randint(1, 3)))
            elif r < .85:
                emit("ERROR", m, fmt("charge failed order=#{o} provider=stripe-eu status=504 upstream request timeout"))
            else:
                emit("INFO", m, fmt("circuit half-open, probing provider"))
        elif m == "orders.service":
            emit("ERROR" if r < .4 else "WARN", m,
                 fmt("order #{o} stuck in PENDING_PAYMENT for " + str(random.randint(6, 40)) + "s"))
        elif m == "db.pool":
            emit("WARN", m, fmt("pool size=16 active=16 idle=0 waiting={p}"))
        elif m == "api.gateway":
            emit("WARN" if r < .6 else "ERROR", m,
                 fmt("POST /v1/checkout %s in {n}0ms" % random.choice(["504", "504", "502", "499"])))
        else:
            emit("WARN", m, fmt("job email.receipt retry id=j{o} reason=upstream"))
        if i == 345:
            emit("ERROR", "payments.client", "circuit OPEN after 5 consecutive failures provider=stripe-eu")
        continue
    if i == 420:
        emit("INFO", "payments.client", "circuit CLOSED provider=stripe-eu recovered")
        continue
    if i == 421:
        emit("WARN", "orders.service", "re-queueing 37 orders from PENDING_PAYMENT")
        continue
    m = random.choice(MODS)
    level = "DEBUG" if random.random() < .12 else "INFO"
    if random.random() < .015:
        level = "WARN"
    emit(level, m, fmt(random.choice(OK[m])))

(out / "checkout.log").write_text("\n".join(lines) + "\n")
GROUPS = {"gateway.log": ("api.gateway", "auth.session"),
          "payments.log": ("payments.client", "orders.service"),
          "worker.log": ("worker.queue", "inventory.sync", "db.pool")}
for name, mods in GROUPS.items():
    (out / name).write_text("".join(l + "\n" for l in lines if l.split()[3] in mods))
print(f"wrote {len(lines)} lines to {out}/ (checkout.log + {', '.join(GROUPS)})")
