pub struct MersenneTwister {
    state: [u32; 624],
    index: usize,
}

impl MersenneTwister {
    pub fn python_seeded(seed: u64) -> Self {
        let mut key: Vec<u32> = Vec::new();
        let mut remaining = seed;
        while remaining > 0 {
            key.push(remaining as u32);
            remaining >>= 32;
        }
        if key.is_empty() {
            key.push(0);
        }
        let mut state = [0u32; 624];
        state[0] = 19_650_218;
        for index in 1..624 {
            let previous = state[index - 1];
            state[index] = 1_812_433_253u32
                .wrapping_mul(previous ^ (previous >> 30))
                .wrapping_add(index as u32);
        }
        let (mut i, mut j) = (1usize, 0usize);
        for _ in 0..624.max(key.len()) {
            let previous = state[i - 1];
            state[i] = (state[i] ^ (previous ^ (previous >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(key[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= 624 {
                state[0] = state[623];
                i = 1;
            }
            if j >= key.len() {
                j = 0;
            }
        }
        for _ in 0..623 {
            let previous = state[i - 1];
            state[i] = (state[i] ^ (previous ^ (previous >> 30)).wrapping_mul(1_566_083_941))
                .wrapping_sub(i as u32);
            i += 1;
            if i >= 624 {
                state[0] = state[623];
                i = 1;
            }
        }
        state[0] = 0x8000_0000;
        MersenneTwister { state, index: 624 }
    }

    pub fn next_u32(&mut self) -> u32 {
        if self.index >= 624 {
            for index in 0..624 {
                let bits = (self.state[index] & 0x8000_0000)
                    | (self.state[(index + 1) % 624] & 0x7fff_ffff);
                let mut value = self.state[(index + 397) % 624] ^ (bits >> 1);
                if bits & 1 != 0 {
                    value ^= 0x9908_b0df;
                }
                self.state[index] = value;
            }
            self.index = 0;
        }
        let mut value = self.state[self.index];
        self.index += 1;
        value ^= value >> 11;
        value ^= (value << 7) & 0x9d2c_5680;
        value ^= (value << 15) & 0xefc6_0000;
        value ^ (value >> 18)
    }

    pub fn below(&mut self, limit: u32) -> u32 {
        let bits = u32::BITS - limit.leading_zeros();
        loop {
            let candidate = self.next_u32() >> (32 - bits);
            if candidate < limit {
                return candidate;
            }
        }
    }

    pub fn random(&mut self) -> f64 {
        let high = f64::from(self.next_u32() >> 5);
        let low = f64::from(self.next_u32() >> 6);
        (high * 67_108_864.0 + low) / 9_007_199_254_740_992.0
    }

    pub fn uniform(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.random()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mersenne_twister_matches_python_random() {
        let mut generator = MersenneTwister::python_seeded(739_583);
        assert_eq!(generator.next_u32(), 522_736_240);
        assert_eq!(generator.next_u32(), 2_414_792_858);
        assert_eq!(MersenneTwister::python_seeded(42).next_u32(), 2_746_317_213);
    }

    #[test]
    fn uniform_matches_python_random() {
        let mut generator = MersenneTwister::python_seeded(7);
        assert_eq!(generator.uniform(-0.96, 0.98), -0.331764436223665);
        assert_eq!(generator.uniform(-180.0, 180.0), -125.6942973871793);
    }
}
