# Contributing to Write On

Thanks for taking an interest in Write On.

## Scope and Philosophy

Write On is inspired by [Jason Fried's original Write On post and thread on X](https://x.com/jasonfried/status/2105403067793584590) and built as a cross-platform desktop port of [`joeysim/write-on-replica`](https://github.com/joeysim/write-on-replica).

The goal of this project is to stay small, calm, and faithful to Jason's original idea:

- **Bug fixes and performance improvements are very welcome.**
- **New features are unlikely to be accepted.** Write On is intentionally opinionated and minimal, not a general-purpose or extensible editor. If you have an idea that goes beyond fixing a bug or improving performance, please open an issue to discuss it before spending time on a pull request.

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
