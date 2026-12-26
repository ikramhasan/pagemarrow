# Install

Widget runs on Linux, macOS and Windows. You need a recent version of the runtime, and about ten megabytes of disk space.

## Command line

Install the tool with the package manager, then check that it works by asking for the version:

```bash
pkg install widget
widget --version
```

## Library

Import the package and call `run()` with a path. It returns the number of files that were changed:

```python
import widget

n = widget.run("./src")
print(n)
```

> [!warning] Warning
> Running the tool on a folder without a backup can overwrite your files.

The running time grows with $n \log n$, where n is the number of files.

## Citation

```
@software{widget, title={Widget}, year={2026}}
```
