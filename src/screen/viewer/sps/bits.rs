//! Ler e escrever bit a bit o conteúdo de uma unidade H.264, sem os bytes que evitam falsos começos.

pub struct Bits {
    data: Vec<u8>,
    /// Em bits: onde se lê, ou quantos se escreveram.
    at: usize,
}

impl Bits {
    pub fn new(payload: &[u8]) -> Bits {
        let mut data = Vec::with_capacity(payload.len());
        for &byte in payload {
            if !(byte == 3 && data.ends_with(&[0, 0])) {
                data.push(byte);
            }
        }
        Bits { data, at: 0 }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn read(&mut self, count: usize) -> Option<u32> {
        let mut value = 0;
        for _ in 0..count {
            let byte = self.data.get(self.at / 8)?;
            value = value << 1 | u32::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(value)
    }

    /// Um número Exp-Golomb.
    pub fn golomb(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.read(1)? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1 << zeros) - 1 + self.read(zeros)?)
    }

    /// Os primeiros `count` bits, para continuar a escrever a partir deles.
    pub fn first(&self, count: usize) -> Bits {
        let mut data = self.data[..count.div_ceil(8)].to_vec();
        if count % 8 != 0 {
            *data.last_mut().unwrap() &= 0xff << (8 - count % 8);
        }
        Bits { data, at: count }
    }

    pub fn put(&mut self, value: u32, count: usize) {
        for shift in (0..count).rev() {
            if self.at / 8 == self.data.len() {
                self.data.push(0);
            }
            self.data[self.at / 8] |= ((value >> shift & 1) as u8) << (7 - self.at % 8);
            self.at += 1;
        }
    }

    pub fn put_golomb(&mut self, value: u32) {
        let length = (value + 1).ilog2() as usize;
        self.put(0, length);
        self.put(value + 1, length + 1);
    }

    /// Fecha com o bit de paragem e volta a proteger as sequências de zeros.
    pub fn finish(mut self) -> Vec<u8> {
        self.put(1, 1);
        let mut out = Vec::with_capacity(self.data.len() + 4);
        for byte in self.data {
            if byte <= 3 && out.ends_with(&[0, 0]) {
                out.push(3);
            }
            out.push(byte);
        }
        out
    }
}
