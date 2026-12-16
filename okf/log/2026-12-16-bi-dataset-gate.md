---
type: log-entry
date: 2026-12-16T18:00
kind: Feature
issues: [370, 373]
---

First slice of bi-platform: crate `ulb-bundle-bi-platform`, the dataset
registry (`bi_datasets`, commands `bi_platform.datasets.index/show/store`)
and the one gate `bi_platform::visible` over the data class and owning unit
of every source service (#368). Hidden and missing datasets answer `404`
alike on both doors; every read command of the bundle is listed as gated
(`every_bi_read_command_declares_its_datasets`). The KPI-04/05 release
stays with the metrics bundle (#108); the page that shows datasets comes
with the renderer (#414) ([BI platform](/architecture/bi-platform.md)).
