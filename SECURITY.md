# Security policy

## Supported versions

Only the latest release receives security fixes.

## Reporting a vulnerability

Please report security problems privately, not in a public issue:

- GitHub: "Report a vulnerability" on the Security tab of the repository
  (private vulnerability reporting):
  https://github.com/DuoHuman/logagent-community/security/advisories/new

Include what you found, how to reproduce it and the version you tested.
You will get an answer within 7 days. Please give us reasonable time to
release a fix before you publish details.

## Scope

LogAgent Community runs locally. Of particular interest:

- the ActivityWatch-compatible HTTP server on `127.0.0.1` (port 5600 by
  default): requests from web pages, DNS rebinding, CORS;
- the `.ics` calendar import (parsing untrusted files, the URL download);
- anything that could make the app send data off the computer, or record
  more than the privacy settings allow;
- the installer and the update of the data folder.
