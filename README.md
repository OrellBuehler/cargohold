<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo/cargohold-dark.svg">
    <img src="assets/logo/cargohold.svg" alt="Cargohold" width="360">
  </picture>
</h1>

A headless CMS in Rust, aiming for compatibility with apps built on [Payload](https://github.com/payloadcms/payload).

Status: a first thin path works. An app written in Rust can create, find and delete documents over REST and from Rust code, in the same Postgres tables as Payload. It is not ready to use.

- [Plan](docs/plan.md): what Cargohold is, how apps are ported, and the order of work
- [Work areas](docs/areas/README.md): who builds what, and the rules for working in parallel
- [Contracts](docs/contracts.md): the interfaces all areas share
- [Compatibility](docs/compatibility.md): how it is proven that Cargohold behaves like Payload

## License

[MIT](LICENSE)
