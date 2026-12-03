# Skype SILK SDK 1.0.9

The fixed-point C sources and public headers come from the Skype release
preserved at [collects/silk](https://github.com/collects/silk/tree/11d833e5ddb60c2a40eb24a3e29dc3aacfaa92e5).
The import normalizes line endings and trailing whitespace. Only the portable
C implementation and its headers are included. The original terms are in
[LICENSE](LICENSE).

Silkr bounds decoder packet access and initializes inspection state before
parsing. Portability changes retain the SDK's fixed-point arithmetic and
make compiler diagnostics fatal for the vendored C build.
