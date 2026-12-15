"""Fetch every route the web client calls and check each response against web/src/api/types.ts.

Usage: python3 -I scripts/check_api.py [BASE_URL]   (default http://127.0.0.1:7733)

Run it against `cardwatch serve --no-schedule` on a scratch database: it marks a statement paid
and recategorizes a merchant. It never calls POST /api/sync. Prints one line per route and exits
non-zero on any mismatch.
"""

import json
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

BASE = sys.argv[1] if len(sys.argv) > 1 else "http://127.0.0.1:7733"

# Schemas mirror web/src/api/types.ts. A type is a Python type, a tuple of allowed literals,
# a dict (object with exactly these keys; "key?" may be absent), a one-item list (array of),
# or a ("nullable", T) pair.
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")
MONTH = re.compile(r"^\d{4}-\d{2}$")
STATUS = ("pass", "warn", "fail")
DUE = ("paid", "upcoming", "due_soon", "due_tomorrow", "due_today", "overdue")
KIND = ("purchase", "payment", "refund", "cashback", "fee", "interest", "tax", "emi")


def nullable(t):
    return ("nullable", t)


CARD = {"id": str, "bank": ("hdfc", "icici", "axis"), "product": str, "last4": nullable(str),
        "reward_unit": ("inr_cashback", "points", "neucoins"), "active": bool, "color": str}
CHECK = {"id": str, "status": STATUS, "message": str}
SUMMARY = {"id": str, "bank": str, "product": str, "card_ids": [str], "statement_date": DATE,
           "period_start": DATE, "period_end": DATE, "due_date": DATE, "total_due": int, "minimum_due": int,
           "previous_balance": int, "payments_and_credits": int, "purchases_and_debits": int,
           "finance_charges": int, "rewards": nullable({"earned": int, "bonus": int, "unit": str}),
           "checks": [CHECK], "worst": STATUS, "due_state": DUE, "paid_on": nullable(DATE)}
TXN = {"id": int, "statement_id": str, "card_id": str, "date": DATE, "description": str, "merchant": str,
       "category": str, "amount": int, "direction": ("debit", "credit"), "kind": KIND,
       "reward": nullable({"amount": int, "unit": str})}
DETAIL = {**SUMMARY, "txns": [TXN]}
OVERVIEW = {
    "total_outstanding": int,
    "next_due": nullable({"date": DATE, "card_ids": [str], "amount": int}),
    "cards": [{"card": CARD, "latest": nullable(SUMMARY)}],
    "upcoming": [{"date": DATE, "statement_id": str, "card_ids": [str], "amount": int, "due_state": DUE}],
    "alerts": [{"level": STATUS, "message": str, "statement_id?": str}],
    "sync": {"last_gmail_sync": nullable(str), "gmail_ok": bool},
}
MONTHLY = [{"month": MONTH, "card_id": str, "spend": int}]
CATEGORIES = [{"category": str, "spend": int, "prev_month": int}]
MERCHANTS = [{"merchant": str, "spend": int, "count": int}]
RECURRING = {
    "subscriptions": [{"merchant": str, "card_id": str, "monthly": int, "last_charged": DATE, "months_seen": int,
                       "price_history": [{"month": MONTH, "amount": int}]}],
    "emis": [{"description": str, "card_id": str, "monthly": int, "months_left": nullable(int)}],
    "annual_subscription_cost": int,
}
FORECAST = {"month": MONTH, "fixed": {"subscriptions": int, "emis": int},
            "variable": {"p25": int, "median": int, "p75": int}, "total": {"low": int, "mid": int, "high": int},
            "months_of_history": int}
CHARGES = {"charges": [TXN], "yearly": [{"year": int, "total": int}]}
REWARDS = [{"month": MONTH, "card_id": str, "earned": int, "unit": str, "inr_value": int}]
TXN_PAGE = {"rows": [TXN], "total": int}
HEALTH = {"ok": bool, "version": str, "db_statements": int, "gmail_ok": bool}


def check(value, schema, path="$"):
    if isinstance(schema, tuple) and len(schema) == 2 and schema[0] == "nullable":
        return [] if value is None else check(value, schema[1], path)
    if isinstance(schema, re.Pattern):
        return [] if isinstance(value, str) and schema.match(value) else [f"{path}: {value!r} does not match {schema.pattern}"]
    if isinstance(schema, tuple):
        return [] if value in schema else [f"{path}: {value!r} not one of {schema}"]
    if isinstance(schema, list):
        if not isinstance(value, list):
            return [f"{path}: expected array, got {type(value).__name__}"]
        return [e for i, v in enumerate(value) for e in check(v, schema[0], f"{path}[{i}]")]
    if isinstance(schema, dict):
        if not isinstance(value, dict):
            return [f"{path}: expected object, got {type(value).__name__}"]
        errors = []
        keys = {k.rstrip("?"): k.endswith("?") for k in schema}
        for key, optional in keys.items():
            if key not in value:
                if not optional:
                    errors.append(f"{path}.{key}: missing")
                continue
            errors += check(value[key], schema[key + "?" if optional else key], f"{path}.{key}")
        errors += [f"{path}.{k}: not in the TypeScript type" for k in value if k not in keys]
        return errors
    if schema is int:
        return [] if isinstance(value, int) and not isinstance(value, bool) else [f"{path}: expected integer, got {value!r}"]
    return [] if isinstance(value, schema) else [f"{path}: expected {schema.__name__}, got {value!r}"]


def call(method, path, params=None, body=None):
    url = BASE + path + ("?" + urllib.parse.urlencode(params) if params else "")
    headers = {"accept": "application/json"}
    if method != "GET":
        headers["x-cardwatch"] = "1"
    data = None
    if body is not None:
        headers["content-type"] = "application/json"
        data = json.dumps(body).encode()
    req = urllib.request.Request(url, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=10) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as e:
        return e.code, json.load(e)


def main():
    failures = 0

    def expect(label, method, path, schema, params=None, body=None):
        nonlocal failures
        status, value = call(method, path, params, body)
        errors = [f"HTTP {status}: {value}"] if status != 200 else check(value, schema)
        failures += bool(errors)
        size = len(value) if isinstance(value, list) else len(value.get("rows", value.get("charges", []))) if isinstance(value, dict) else 0
        print(f"{'ok ' if not errors else 'BAD'} {method} {path}{'?' + urllib.parse.urlencode(params) if params else ''}  ({size} items)")
        for e in errors[:10]:
            print(f"      {e}")
        return value

    overview = expect("overview", "GET", "/api/overview", OVERVIEW)
    cards = expect("cards", "GET", "/api/cards", [CARD])
    statements = expect("statements", "GET", "/api/statements", [SUMMARY])
    card = next(c["id"] for c in cards if c["id"].startswith("icici"))
    expect("statements by card", "GET", "/api/statements", [SUMMARY], {"card": card, "from": "2026-01-01", "to": "2026-12-31"})
    detail = expect("statement", "GET", f"/api/statements/{statements[0]['id']}", DETAIL)
    month = detail["statement_date"][:7]
    expect("monthly", "GET", "/api/spend/monthly", MONTHLY, {"from": "2026-01", "to": "2026-12"})
    expect("categories", "GET", "/api/spend/categories", CATEGORIES, {"month": month})
    expect("categories by card", "GET", "/api/spend/categories", CATEGORIES, {"month": month, "card": card})
    merchants = expect("merchants", "GET", "/api/merchants/top", MERCHANTS, {"from": f"{month}-01", "to": month, "limit": 8})
    expect("merchants by card", "GET", "/api/merchants/top", MERCHANTS, {"from": f"{month}-01", "to": month, "limit": 8, "card": card})
    expect("recurring", "GET", "/api/recurring", RECURRING)
    expect("forecast", "GET", "/api/forecast", FORECAST)
    expect("charges", "GET", "/api/charges", CHARGES)
    rewards = expect("rewards", "GET", "/api/rewards/monthly", REWARDS)
    expect("txns", "GET", "/api/txns", TXN_PAGE, {"page": 1, "page_size": 2000})
    expect("txns filtered", "GET", "/api/txns", TXN_PAGE,
           {"card": card, "kind": "purchase", "from": f"{month}-01", "to": f"{month}-28", "page": 1, "page_size": 2000})
    expect("health", "GET", "/api/health", HEALTH)
    unpaid = next((s for s in statements if s["paid_on"] is None), statements[0])
    paid = expect("mark paid", "POST", f"/api/statements/{unpaid['id']}/paid", SUMMARY, body={"paid_on": "2026-12-10"})
    if merchants:
        expect("set category", "PUT", f"/api/merchants/{urllib.parse.quote(merchants[0]['merchant'])}/category",
               {"updated": int}, body={"category": "Shopping"})

    cashback = [s["rewards"] for s in statements if s["rewards"] and s["rewards"]["unit"] == "inr_cashback"]
    print(f"cashback rewards (whole rupees): {[r['earned'] for r in cashback]}; "
          f"monthly cashback rows: {[(r['earned'], r['inr_value']) for r in rewards if r['unit'] == 'inr_cashback']}")
    print(f"paid -> {paid.get('paid_on')} {paid.get('due_state')}; outstanding before {overview['total_outstanding']}")
    print("RESULT", "PASS" if failures == 0 else f"FAIL ({failures} route(s))")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
