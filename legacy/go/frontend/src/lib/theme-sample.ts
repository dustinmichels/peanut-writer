// The sample Template Studio can show in place of the document: placeholder text
// with one of everything a theme styles (but a figure, which needs a file).

const body = `
[TOC]

# Lorem ipsum dolor

Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat.[^1]

Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur, with **bold**, *italic*, \`inline code\` and [a link](https://example.com). Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.

## Consectetur adipiscing

Sed ut perspiciatis unde omnis iste natus error sit voluptatem accusantium doloremque laudantium, totam rem aperiam, eaque ipsa quae ab illo inventore veritatis et quasi architecto beatae vitae dicta sunt explicabo.

- Nemo enim ipsam voluptatem
- Quia voluptas sit aspernatur
  - Aut odit aut fugit
    - Sed quia consequuntur
- Magni dolores eos

1. Neque porro quisquam est
2. Qui dolorem ipsum quia dolor
3. Sit amet consectetur

> [!NOTE] Nota bene
> Nam libero tempore, cum soluta nobis est eligendi optio cumque nihil impedit.

> Quis autem vel eum iure reprehenderit qui in ea voluptate velit esse quam nihil molestiae consequatur, vel illum qui dolorem eum fugiat quo voluptas nulla pariatur.

### Tempor incididunt

At vero eos et accusamus et iusto odio dignissimos ducimus qui blanditiis praesentium voluptatum deleniti atque corrupti quos dolores (@tbl:sample).

| Lorem    | Ipsum | Dolor |
| :------- | :---: | ----: |
| Sit amet |  12   | 3,400 |
| Elit sed |   7   | 1,250 |
| Eiusmod  |  31   |   980 |
| Tempor   |   4   |   615 |

Table: Lorem ipsum dolor sit amet {#tbl:sample}

\`\`\`python
def lorem(ipsum):
    return [dolor for dolor in ipsum if dolor.sit()]
\`\`\`

$$ e^{i\\pi} + 1 = 0 $$

# Ut enim ad minim

Et harum quidem rerum facilis est et expedita distinctio. Nam libero tempore, cum soluta nobis est eligendi optio cumque nihil impedit quo minus id quod maxime placeat facere possimus, omnis voluptas assumenda est, omnis dolor repellendus.

Temporibus autem quibusdam et aut officiis debitis aut rerum necessitatibus saepe eveniet ut et voluptates repudiandae sint et molestiae non recusandae. Itaque earum rerum hic tenetur a sapiente delectus, ut aut reiciendis voluptatibus maiores alias consequatur aut perferendis doloribus asperiores repellat.

[^1]: Lorem ipsum dolor sit amet, a footnote.
`;

// themeSample is the sample as a document using template id.
export function themeSample(template: string): string {
  return `---
title: Lorem Ipsum Dolor Sit Amet
subtitle: Consectetur adipiscing elit
author: Marcus Tullius
date: December 2026
header: Lorem Ipsum
template: ${template}
---
${body}`;
}
