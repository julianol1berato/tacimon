//! Revisão e limpeza do Docker.
use super::*;

impl App {
    pub(super) fn abrir_revisao(&self) {
        self.abrir(Painel::Nenhum);
        self.op_cache.set_active(true);
        self.op_soltas.set_active(false);
        self.resultado.set_visible(false);
        self.revisao.set_visible(true);
        self.preparar_revisao();
        self.atualizar_alerta();
        let _ = self.canais.pedidos.send(Pedido::Atualizar);
    }

    pub(super) fn preparar_revisao(&self) {
        let (d, limpando) = {
            let e = self.e.borrow();
            (e.docker.clone().unwrap_or_default(), e.limpando)
        };
        for (c, nome, v) in [
            (&self.op_cache, "Cache de build sem uso", d.cache_livre),
            (&self.op_soltas, "Imagens sem nome", d.soltas),
        ] {
            c.set_label(Some(&format!("{nome}: {}", bytes(v))));
            c.set_sensitive(v > 0 && !limpando);
            if v == 0 {
                c.set_active(false);
            }
        }
        self.cancelar.set_sensitive(!limpando);
        self.cancelar
            .set_label(if self.resultado.is_visible() && !limpando {
                "Fechar"
            } else {
                "Cancelar"
            });
        self.rotular_apagar();
    }

    pub(super) fn rotular_apagar(&self) {
        let e = self.e.borrow();
        let d = e.docker.clone().unwrap_or_default();
        let total = if self.op_cache.is_active() {
            d.cache_livre
        } else {
            0
        } + if self.op_soltas.is_active() {
            d.soltas
        } else {
            0
        };
        self.apagar.set_label(&if total > 0 {
            format!("Apagar {}", bytes(total))
        } else {
            "Apagar".into()
        });
        self.apagar.set_sensitive(total > 0 && !e.limpando);
    }
}
