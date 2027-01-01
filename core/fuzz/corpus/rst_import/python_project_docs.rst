=============
Frobnicator
=============

Frobnicator is a small library for turning widgets into gadgets.
It is documented with Sphinx; this page follows the layout of a typical
project ``index.rst``.

.. toctree::
   :maxdepth: 2
   :caption: Contents

   installation
   api/index
   changelog

.. include:: ../README.rst

Installation
============

Install the package with :command:`pip`:

.. code-block:: console

   $ python -m pip install frobnicator

The package supports Python 3.9 and newer. See :ref:`the support policy <support>`
and the `project page <https://example.org/frobnicator>`_ for details.

.. note::

   Frobnicator never reads your configuration files unless you ask it to.

.. warning:: Version 1.x is no longer maintained.

Quick start
-----------

.. code-block:: python
   :linenos:

   import frobnicator

   gadget = frobnicator.convert(widget, strict=True)

Options
~~~~~~~

:Author: Ada Example
:Version: 2.4

=========  =======  ==========================
Option     Default  Meaning
=========  =======  ==========================
strict     False    Raise on unknown fields
jobs       1        Number of worker processes
=========  =======  ==========================

+----------+---------+
| Level    | Meaning |
+==========+=========+
| ``info`` | Normal  |
+----------+---------+
| ``warn`` | Check   |
+----------+---------+

API reference
=============

.. automodule:: frobnicator
   :members:

.. function:: convert(widget, *, strict=False)

   Convert a widget.

.. versionadded:: 2.0
   The ``strict`` argument.

.. raw:: html

   <script>window.alert("not here")</script>

.. literalinclude:: ../examples/basic.py
   :language: python

Term
    The definition of a term, with a *nested emphasis* and **strong** text.

- First item
- Second item with a footnote [1]_

  - Nested item

1. Step one
2. Step two

.. math::

   e^{i\pi} + 1 = 0

.. [1] Footnotes are kept as plain paragraphs.

.. _support: https://example.org/frobnicator/support
