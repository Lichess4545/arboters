Read this when: you rework an existing module to bring it in line with these guides, rather than adding a feature.
It contains: the order areas are taken in, how to score one, and what the work hands back.

# Improving an area

- The aim is code that is easier to understand, more concise, and more flexible, with each module isolated behind a clear boundary ([isolation](../architecture/isolation.md)). Good design beats line count, and behaviour does not change.
- Take areas from the inside of the hexagon outward. Start with the modules that depend on nothing in the crate (`chat`, `telemetry`), then the core domains, then the domains around them, then the adapters, then `app`. An inner module's surface then settles before its callers are reworked.
- Score the whole module, not a diff, against the checklist in [review](../review.md), and against the checks in [isolation](../architecture/isolation.md).
- Fix the area's [known deviations](../architecture/known-deviations.md), and remove their entries.
- Change a guide only for a reason in [guides](guides.md). Bringing code in line with a guide is not one.
- One area per pull request. If a good fix needs a design change that ripples well beyond imports in other modules, propose the design before building it.
- Hand back a page that explains the change to a reviewer:
  - a before and after diagram of the module's boundary and dependencies;
  - each finding, with the rule, the change, and the file;
  - each guide change, with its reason from [guides](guides.md);
  - what was deliberately left alone, and why.

  Use only numbers that were measured ([evidence](evidence.md)).
