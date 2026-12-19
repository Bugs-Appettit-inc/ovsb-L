# Matriz de alvos e testes

Creditos: bugsappetit.

| Perfil | Entrypoint gerado | Bloqueios | Prova nesta rodada |
|---|---|---|---|
| host | `main` | nenhum | VM + binario C gcc |
| desktop | `main` | nenhum | mesmo lowering do host |
| os | `kmain` | nenhum | terminal VM + binario C |
| frame | `frame_loop` | `le_char` | bola VM + binario C |
| mcu | `reset_handler` | `print` de texto, `fb_set`, `fb_clear` | checker rejeita simbolo bloqueado; sem placa fisica |

## Validacao

```sh
python3 -m unittest discover -s tests -v
python3 tools/bench.py
```

Cobertura: hello/fib/fix, warnings de bits, `manual:`/`asm`, sintaxes antigas rejeitadas, funcoes unicas (repeat/register/only/saturante + aliases bounded/mmio/gate/static), Ovsb OSL
invalido, erros de nome/aridade/divisao literal/sintaxe, bloqueio MCU,
adaptador math com valores conferidos, terminal com comandos reais,
bola deterministica em 3 execucoes com framebuffer nao vazio, lowering
C dos tres exemplos compilado e executado.

Limites: QEMU bare-metal e hardware real nao foram exercitados nesta
rodada; a emulacao provada e a VM do toolchain e o binario C no host.
Numeros reais ficam em `logs/bench.json`, gerado por medicao, com
host e versao do Python registrados no proprio arquivo.
