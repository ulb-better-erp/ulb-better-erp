#!/usr/bin/env python3
"""Signs in to a demo with Keycloak (compose.keycloak.yaml) the way a browser
does: the platform's redirect, Keycloak's login form, the callback. Exits 0
when the platform's start page answers signed in, 1 otherwise.

    python3 tests/keycloak/sign_in.py http://localhost:8000 EMAIL PASSWORD
"""

import html
import http.cookiejar
import re
import sys
import urllib.parse
import urllib.request


def main(base: str, email: str, password: str) -> int:
    jar = http.cookiejar.CookieJar()
    # Straight to the demo, never through an HTTP proxy of the environment.
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), urllib.request.HTTPCookieProcessor(jar))
    with opener.open(f"{base}/auth/oidc/redirect") as answer:
        page = answer.read().decode()
        at = answer.url
    match = re.search(r'<form[^>]*id="kc-form-login"[^>]*action="([^"]+)"', page)
    if not match:
        print(f"no Keycloak login form at {at}")
        return 1
    action = html.unescape(match.group(1))
    # Keycloak marks its cookies Secure; a browser sends them to http://localhost
    # anyway (a secure context), Python's jar does not.
    if urllib.parse.urlparse(action).hostname in ("localhost", "127.0.0.1"):
        for cookie in jar:
            cookie.secure = False
    form = urllib.parse.urlencode({"username": email, "password": password, "credentialId": ""}).encode()
    with opener.open(action, data=form) as answer:
        final = answer.url
        body = answer.read().decode()
    # Signed in: back on the platform's start page, which sends guests to /login.
    if final.startswith(base) and urllib.parse.urlparse(final).path == "/" and '"user":{' in body:
        print(f"signed in as {email}, at {final}")
        return 0
    print(f"not signed in, ended at {final}")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1].rstrip("/"), sys.argv[2], sys.argv[3]))
