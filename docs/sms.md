# SMS hub

An SMS hub exchanges texts with other sites over SMPP. It is disabled by default. To connect to a hub, add this section to the configuration:

```yaml
sms_hub:
  enabled: true
  role: client
  hub_addr: "192.0.2.1:2775"
  system_id: "site-id"
  password: "secret"
```

`system_id` must have 1 to 15 printable ASCII characters, and `password` must have 1 to 8.

When `role` is `server`, the base station waits for the hub to connect instead. `listen_addr` sets the address, and the default is `127.0.0.1:2775`.

A text from a phone to a number that no local subscriber has is sent to the hub. If the hub does not accept the text within 24 hours, delivery fails.

The SMPP connection is not encrypted. Use it only on a trusted network. Git ignores `config/*.local.*`, so keep the configuration with the password in a file such as `config/bts.local.yaml`.
