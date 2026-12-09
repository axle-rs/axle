---
title: Telemetry
description: Axle collects no usage data, and what to expect when you send your runs to OpenTelemetry yourself.
---

Axle collects nothing. It doesn't send any data about you, your repository or how you use it, and it never will without asking you first.

This is different from [sending your runs to OpenTelemetry](/docs/reference/run/#opentelemetry): when you set `OTEL_EXPORTER_OTLP_ENDPOINT`, Axle sends a trace of each run to that collector, which you run or choose yourself. Without it, nothing is sent.
