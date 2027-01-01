# Reporting a failure

Open the form **Something went wrong** ([new issue](https://github.com/Iqleb/Iqleb/issues/new/choose))
and give, under **What went wrong?**:

1. Which check failed, in your own words.
2. The exact console output of the failing script (copy-paste).
3. For a crash/freeze: on register, on menu open, or on clicking a
   format, and roughly how many menu opens preceded it. If a particular file
   makes Iqleb crash or hang, do not open an issue: report it through
   [SECURITY.md](../../../SECURITY.md).
4. The Windows build number (Part 1, step 6).
5. The commit you built (`git rev-parse --short HEAD`).
