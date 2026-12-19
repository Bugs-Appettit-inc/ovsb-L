# Departamento de discussao — decisoes

Creditos: bugsappetit.

Papeis ouvidos antes do codigo definitivo: Arquiteto de Compiladores,
Cetico de Memoria, Bare-Metal/ABI, FFI/Adaptadores, Auditor de
Docs/Testes.

## Convergencia

- Linguagem imperativa pequena, verificada estaticamente, sem objetos,
  closures, generics, excecoes, threads ou despacho dinamico na v0.
- Sem heap implicito, sem float escondido, sem GC: `fix` Q16.16 e
  vetores estaticos sustentam MCU e OS simples.
- `main` logico unico; entrypoint real e do perfil
  (`main`/`kmain`/`reset_handler`/`frame_loop`).
- Adaptador declara precisao e custo; simbolo sem lowering seguro e
  bloqueado com motivo, nunca emulado em silencio.
- Validacao P0: compilador sem crash em entrada invalida, terminal com
  roteiro repetivel, bola com hash deterministico, metricas medidas,
  integracao adiada sem diff no nucleo do Ovsb-Os.

## Discordancias resolvidas

- Everywhere estilo Java contra ultra leve: perfis com bloqueio de
  simbolos vencem runtime universal.
- Bytecode de pilha completo contra entrega na noite: VM deterministica
  sobre AST verificada + IR textual + lowering C; bytecode binario
  fica como proximo passo, sem fingir que ja existe.
- Precisao math contra memoria: LUT de 260 bytes + interpolacao;
  erro de quantizacao declarado.
