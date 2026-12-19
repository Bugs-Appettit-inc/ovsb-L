# Integracao adiada com Ovsb-Os

Creditos: bugsappetit.

Nada aqui altera o nucleo do Ovsb-Os. Este pacote e o contrato para
plugar depois da validacao aprovada.

## Contrato de plataforma esperado

O alvo fornece, por perfil `os`:

- `read_char() -> int`: proximo byte ou -1 em EOF.
- `print/print_char`: saida do terminal (print despacha pela categoria).
- `ticks() -> int`: contador monotonico.
- `mem_peek/mem_poke`: janela de memoria declarada pelo alvo, com
  limites proprios; fora da janela deve falhar de forma controlada.
- `tela_limpa/tela_ponto/tela_largura/tela_altura`: framebuffer software, sem GPU.
- Entrypoint: `kmain` gerado chama o `def main()` do programa ovsb-L.

## Roteiro de plug-in futuro

1. Compilar programa ovsb-L com `--profile os` e guardar IR + C gerado.
2. Ligar builtins aos servicos reais do Ovsb-Os atras de shim proprio,
   fora do nucleo, desligado por padrao.
3. Rodar o roteiro do terminal (`help/ticks/mem/echo/ver/exit`) no alvo
   e comparar saida com `logs/bench.json`.
4. Rodar a bola 3600 frames e comparar hash de saida/framebuffer.
5. So depois de hashes e terminal baterem, discutir entrada no nucleo.

## Criterio de aceite

Terminal responde sem travar, comando desconhecido devolve prompt,
bola deterministica, nenhum simbolo bloqueado entra no build e o diff
do nucleo so aparece na etapa aprovada, nunca nesta rodada.
