"""Superset of the BI platform (compose.bi.yaml, okf/architecture/bi-platform.md).

Viewers never sign in here: the platform embeds dashboards with guest
tokens it mints after its own data-class check (#377). Authors sign in with
the same OIDC provider as the platform when OIDC_* is set, else with the
local admin (demo and test only). Every secret comes from a file.
"""

import os

import requests
from flask_appbuilder.security.manager import AUTH_DB, AUTH_OAUTH
from superset.security import SupersetSecurityManager

SECRETS = "/run/bi-secrets"


def secret(name: str) -> str:
    with open(os.path.join(SECRETS, name), encoding="utf-8") as handle:
        return handle.read()


SECRET_KEY = secret("secret_key")
SQLALCHEMY_DATABASE_URI = secret("superset_meta_url")

# Behind the BI proxy, which sets X-Forwarded-*.
ENABLE_PROXY_FIX = True
# The platform's origin, the only page allowed to frame Superset.
PLATFORM_ORIGIN = os.environ["ULB_PLATFORM_ORIGIN"]

FEATURE_FLAGS = {
    "EMBEDDED_SUPERSET": True,
    # Guests get row-level-security clauses from the platform (#377), never templates of their own.
    "ENABLE_TEMPLATE_PROCESSING": False,
}
# The role a guest token acts as; #377 gives it read access to the
# dashboards' datasets only (no SQL Lab, no explore, no export).
GUEST_ROLE_NAME = "Embedded"
GUEST_TOKEN_JWT_EXP_SECONDS = 300

# Superset's own headers, with the platform as the only frame ancestor.
TALISMAN_ENABLED = True
TALISMAN_CONFIG = {
    "content_security_policy": {
        "base-uri": ["'self'"],
        "default-src": ["'self'"],
        "img-src": ["'self'", "blob:", "data:"],
        "worker-src": ["'self'", "blob:"],
        "connect-src": ["'self'"],
        "object-src": "'none'",
        "style-src": ["'self'", "'unsafe-inline'"],
        "script-src": ["'self'", "'strict-dynamic'"],
        "frame-ancestors": [PLATFORM_ORIGIN],
    },
    "content_security_policy_nonce_in": ["script-src"],
    "force_https": False,
    "session_cookie_secure": PLATFORM_ORIGIN.startswith("https://"),
    "frame_options": None,
}
SESSION_COOKIE_SECURE = PLATFORM_ORIGIN.startswith("https://")
SESSION_COOKIE_SAMESITE = "None" if SESSION_COOKIE_SECURE else "Lax"
WTF_CSRF_ENABLED = True
# No cache server: the BI stack holds nothing that must survive a restart.
CACHE_CONFIG = {"CACHE_TYPE": "SimpleCache"}
DATA_CACHE_CONFIG = CACHE_CONFIG
RATELIMIT_STORAGE_URI = "memory://"
SQLLAB_CTAS_NO_LIMIT = False
# CSV and other exports stay off for everyone until a slice decides otherwise.
ALLOWED_EXTENSIONS: set[str] = set()


class OidcSecurityManager(SupersetSecurityManager):
    """Reads the profile from the provider's user info endpoint (OIDC_USERINFO_URL)."""

    def oauth_user_info(self, provider, response=None):  # noqa: ANN001, ANN201
        if provider != "oidc":
            return {}
        token = response["access_token"]
        profile = requests.get(
            os.environ["OIDC_USERINFO_URL"],
            headers={"Authorization": f"Bearer {token}"},
            timeout=10,
        ).json()
        return {
            "username": f"oidc_{profile['sub']}",
            "email": profile.get("email", ""),
            "first_name": profile.get("given_name", ""),
            "last_name": profile.get("family_name", ""),
        }


OIDC = all(os.environ.get(name) for name in ("OIDC_AUTHORIZE_URL", "OIDC_TOKEN_URL", "OIDC_USERINFO_URL", "OIDC_CLIENT_ID"))
if OIDC:
    AUTH_TYPE = AUTH_OAUTH
    CUSTOM_SECURITY_MANAGER = OidcSecurityManager
    OAUTH_PROVIDERS = [
        {
            "name": "oidc",
            "icon": "fa-key",
            "token_key": "access_token",
            "remote_app": {
                "client_id": os.environ["OIDC_CLIENT_ID"],
                # A Compose secret of the production setup, like the platform's own.
                "client_secret": open("/run/secrets/oidc_client_secret", encoding="utf-8").read().strip(),
                "access_token_url": os.environ["OIDC_TOKEN_URL"],
                "authorize_url": os.environ["OIDC_AUTHORIZE_URL"],
                "client_kwargs": {"scope": "openid email profile"},
            },
        }
    ]
    # A new author starts without rights; an admin grants a role (identity.md: fewest rights first).
    AUTH_USER_REGISTRATION = True
    AUTH_USER_REGISTRATION_ROLE = "Public"
else:
    AUTH_TYPE = AUTH_DB
