//! Quando avisar: exige leituras seguidas acima do limite e só sai com folga, para não piscar.
use std::time::{Duration, Instant};

const SEGUIDAS: u32 = 3;

pub struct Alerta {
    pub limite: f64,
    folga: f64,
    acima: u32,
    ativo: bool,
    adiado: Option<Instant>,
}

impl Alerta {
    pub fn novo(limite: f64, folga: f64) -> Self {
        Self {
            limite,
            folga,
            acima: 0,
            ativo: false,
            adiado: None,
        }
    }

    pub fn avaliar(&mut self, valor: Option<f64>, agora: Instant) -> bool {
        let v = valor.unwrap_or(0.0);
        self.acima = if v >= self.limite { self.acima + 1 } else { 0 };
        if self.acima >= SEGUIDAS {
            self.ativo = true;
        } else if v < self.limite - self.folga {
            self.ativo = false;
        }
        self.ativo && self.adiado.is_none_or(|a| agora >= a)
    }

    pub fn adiar(&mut self, agora: Instant, por: Duration) {
        self.adiado = Some(agora + por);
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn pico_nao_avisa_e_saida_tem_folga() {
        let t = Instant::now();
        let mut a = Alerta::novo(85.0, 5.0);
        assert!(!a.avaliar(Some(95.0), t));
        assert!(!a.avaliar(Some(60.0), t));
        for _ in 0..2 {
            assert!(!a.avaliar(Some(90.0), t));
        }
        assert!(a.avaliar(Some(90.0), t));
        assert!(a.avaliar(Some(82.0), t));
        assert!(!a.avaliar(Some(79.0), t));
    }
    #[test]
    fn adiado_volta_depois_do_prazo() {
        let t = Instant::now();
        let mut a = Alerta::novo(85.0, 5.0);
        for _ in 0..3 {
            a.avaliar(Some(90.0), t);
        }
        a.adiar(t, Duration::from_secs(60));
        assert!(!a.avaliar(Some(90.0), t + Duration::from_secs(59)));
        assert!(a.avaliar(Some(90.0), t + Duration::from_secs(60)));
    }
}
