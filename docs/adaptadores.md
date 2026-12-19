# Adaptadores multi-linguagem

Creditos: bugsappetit.

Gerador: `./target/release/ovsb-l adapter`.
Saida: `build/math_adapter.ovsb` + `build/math_adapter_report.json`.

## python.math demonstrado

| Simbolo | Lowering | Nota |
|---|---|---|
| `math_sin` (from `sin`) | LUT 65 entradas, 260 bytes, interpolacao linear, Q16.16 | erro de quantizacao da tabela e do pi aproximado |
| `math_cos` (from `cos`) | `math_sin(x + pi/2)` | herda o erro do seno |
| `math_sqrt` (from `sqrt`) | Newton, 24 iteracoes, Q16.16 | dominio x <= 0 retorna 0, documentado |

Bloqueados em bare-metal nesta rodada, com motivo no relatorio JSON:
`log`, `exp`, `pow`, `tan`, `asin`, `acos`, `atan2`, `sinh`, `gamma`,
`erf`. Bloqueio e explicito: chamar simbolo bloqueado nao gera shim
silencioso.

Tree-shaking atual: o adaptador gerado so contem os tres simbolos
rebaixados e a LUT; simbolos bloqueados nao entram no fonte gerado.
Shims de outras linguagens seguem o mesmo contrato: declarar simbolo,
precisao, custo de memoria e motivo de bloqueio por perfil antes de
gerar codigo.
