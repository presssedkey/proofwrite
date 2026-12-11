# Contributing to Proofwrite

Thanks for taking an interest in Proofwrite.

## Scope and Philosophy

Proofwrite is completely inspired by [Jason Fried's Write On posts on X](https://x.com/jasonfried/status/2105403067793584590) and built on top of [Joey Simhon's open-source `write-on-replica`](https://github.com/joeysim/write-on-replica).

The goal of this project is to stay small, calm, and focused:

- **Bug fixes and performance improvements are very welcome.**
- **New features are unlikely to be accepted.** Proofwrite is intentionally opinionated and minimal, not a general-purpose or extensible editor. If you have an idea that goes beyond fixing a bug or improving performance, please open an issue to discuss it before spending time on a pull request.

## Submitting Changes

1. Keep pull requests focused on a single fix or improvement.
2. Run the full test suite and make sure everything passes:
   ```bash
   npm test
   ```
3. Add or update unit tests when fixing a parser, document model, file handling, or AI client bug.
4. Match the existing vanilla ES-module frontend and Rust backend style without adding unnecessary dependencies.

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
