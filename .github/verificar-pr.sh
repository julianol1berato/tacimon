#!/bin/sh
# Confere as regras de PR do CONTRIBUTING.md.
# Uso: CORPO="descrição do PR" ETIQUETAS="a,b" .github/verificar-pr.sh origin/main
LIMITE=400
erro=0
falha() { echo "::error::$1"; erro=1; }

linhas=$(git diff --numstat "$1...HEAD" -- . ':!Cargo.lock' ':!*.md' ':!*.svg' |
  awk '$1 != "-" { n += $1 + $2 } END { print n + 0 }')
echo "Linhas alteradas: $linhas de $LIMITE"
case ",$ETIQUETAS," in
*,tamanho-ok,*) echo "Tamanho liberado pelo mantenedor." ;;
*) [ "$linhas" -le "$LIMITE" ] || falha "PR com $linhas linhas; o limite é $LIMITE. Divida em PRs menores." ;;
esac

corpo=$(printf '%s\n' "$CORPO" | tr -d '\r')
marcado() { printf '%s\n' "$corpo" | grep -qiE "^- \[x\] $1"; }
campo() { printf '%s\n' "$corpo" | grep -qE "^- $1:[[:space:]]*[^[:space:]<]"; }
if marcado "Usei IA" && marcado "Não usei IA"; then
  falha "Marque só uma opção em \"Uso de IA\"."
elif marcado "Usei IA"; then
  for c in "Ferramenta e modelo" "Onde usei" "Por que usei" "O que conferi"; do
    campo "$c" || falha "Uso de IA: preencha \"$c\"."
  done
elif ! marcado "Não usei IA"; then
  falha "Declare o uso de IA na descrição do PR."
fi
exit $erro
