# Product-boundary decision: new families and cross-family routes

This record states which format families and cross-family routes the product boundaries approve.

## Decision

The decision amends the [product boundaries](../product-boundaries.md). No route in it breaks a fence, so none is rejected.

- Audio, Video, Caption (subtitles) and Archive are approved as new families. Registering a family enables no format.
- Font and Model (3D) are approved as beta families, last in priority.
- The [media editing fence](../product-boundaries.md#media-editing-fence) and the [archive fence](../product-boundaries.md#archive-fence) are approved. The product boundaries hold their text.
- New Tabular, Document and Image inputs need no decision of their own, because they stay inside their family.

## Route rulings

Approval puts a route in scope. It does not mean that the route is built. The table marks what is not built.

| # | Route | Outcome |
|---|---|---|
| 1 | PDF to image | Approved as beta; not built |
| 2 | PDF to tabular | Approved as beta |
| 3 | Deck to PDF and image | Approved as beta |
| 4 | PDF to deck | Approved as beta |
| 5 | Tabular to PDF | Approved as beta |
| 6 | Video to audio | Approved |
| 7 | GIF and video, both directions | Approved as beta; not built |
| 8 | Caption to `plain-text` | Approved |
| 9 | Archive repack only | Approved |
| 10 | Comic archives to PDF | Approved |
| 11 | Font and Model (3D) families | Approved as beta; the glTF and GLB routes are [not built](3d-model-family.md#scope) |

Rejected routes: none.

The fence of each route, and the complete list of approved routes, is in [Cross-family routes](../product-boundaries.md#cross-family-routes). That list also holds Tabular to Markdown, which is not part of this record.

## Consequences

- Beta routes ship behind the [beta tier](../../reference/beta-routes.md) and graduate by [its checklist](../../reference/beta-routes.md#graduating-a-route-to-stable).
- Each approval is subject to the [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency). A route whose only implementation options fail the policy becomes unsupported, with the reason recorded.
- Some routes depend on a further decision:

  | Route | Decision |
  |---|---|
  | Video to audio | [Audio and video engine](media-engine.md) |
  | PDF to image | [PDF page rendering](pdf-page-rendering.md) |
  | Deck to PDF and image, PDF to deck | [Presentation rendering](presentation-rendering.md) |
  | Tabular to PDF | [Text layout, shaping and fonts](text-layout-shaping-font-policy.md) |

- Font and Model work comes after the launch routes.
- No new format family is added before v0.1.0 is tagged.
- The product-boundary paragraph in the root `AGENTS.md` stays accurate and needs no change.
