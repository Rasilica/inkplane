//! Numbers, text and byte arrays as they are written.

use super::Result;

fn short<T>() -> Result<T> {
    Err("unexpected end of data".into())
}

pub struct ByteReader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> ByteReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    pub fn pos(&self) -> usize {
        self.at
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.at
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let Some(out) = self.data[self.at..].get(..count) else { return short() };
        self.at += count;
        Ok(out)
    }

    pub fn read_byte(&mut self) -> Result<u8> {
        let Some(byte) = self.data.get(self.at) else { return short() };
        self.at += 1;
        Ok(*byte)
    }

    pub fn read_var_uint(&mut self) -> Result<u32> {
        let mut out = 0;
        for shift in (0..35).step_by(7) {
            let byte = self.read_byte()?;
            out |= u32::from(byte & 0x7F) << shift;
            if byte < 0x80 {
                return Ok(out);
            }
        }
        Err("a number is too long".into())
    }

    /// The sign is the lowest bit.
    pub fn read_var_int(&mut self) -> Result<i32> {
        let n = self.read_var_uint()?;
        Ok((n >> 1) as i32 ^ -((n & 1) as i32))
    }

    /// The ninth byte is whole.
    pub fn read_var_uint64(&mut self) -> Result<u64> {
        let mut out = 0;
        for shift in (0..56).step_by(7) {
            let byte = self.read_byte()?;
            out |= u64::from(byte & 0x7F) << shift;
            if byte < 0x80 {
                return Ok(out);
            }
        }
        Ok(out | u64::from(self.read_byte()?) << 56)
    }

    pub fn read_var_int64(&mut self) -> Result<i64> {
        let n = self.read_var_uint64()?;
        Ok((n >> 1) as i64 ^ -((n & 1) as i64))
    }

    /// The exponent comes first, and is the only byte of a zero.
    pub fn read_var_float(&mut self) -> Result<f32> {
        if self.data.get(self.at) == Some(&0) {
            self.at += 1;
            return Ok(0.0);
        }
        let bytes = self.take(4)?.first_chunk::<4>().expect("four bytes");
        Ok(f32::from_bits(u32::from_le_bytes(*bytes).rotate_left(23)))
    }

    /// The bytes of a text, up to the zero that ends it.
    pub fn text(&mut self) -> Result<&'a [u8]> {
        let Some(len) = self.data[self.at..].iter().position(|b| *b == 0) else { return short() };
        let out = self.take(len);
        self.at += 1;
        out
    }

    pub fn read_string(&mut self) -> Result<String> {
        std::str::from_utf8(self.text()?).map(str::to_owned).map_err(|e| e.to_string())
    }

    pub fn read_byte_array(&mut self) -> Result<Vec<u8>> {
        let len = self.read_var_uint()? as usize;
        Ok(self.take(len)?.to_vec())
    }
}

#[derive(Debug, Default)]
pub struct ByteWriter {
    data: Vec<u8>,
}

impl ByteWriter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Write behind what `data` holds.
    pub fn after(data: Vec<u8>) -> Self {
        Self { data }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn write_byte(&mut self, value: u8) {
        self.data.push(value);
    }

    pub fn write(&mut self, bytes: &[u8]) {
        self.data.extend_from_slice(bytes);
    }

    pub fn write_var_uint(&mut self, mut value: u32) {
        while value > 0x7F {
            self.data.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.data.push(value as u8);
    }

    pub fn write_var_int(&mut self, value: i32) {
        self.write_var_uint((value << 1 ^ value >> 31) as u32);
    }

    pub fn write_var_uint64(&mut self, mut value: u64) {
        for _ in 0..8 {
            if value <= 0x7F {
                break;
            }
            self.data.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.data.push(value as u8);
    }

    pub fn write_var_int64(&mut self, value: i64) {
        self.write_var_uint64((value << 1 ^ value >> 63) as u64);
    }

    /// Numbers too small to have an exponent become zero.
    pub fn write_var_float(&mut self, value: f32) {
        let bytes = value.to_bits().rotate_right(23).to_le_bytes();
        self.data.extend_from_slice(if bytes[0] == 0 { &[0] } else { &bytes });
    }

    pub fn write_string(&mut self, value: &str) {
        self.data.extend_from_slice(value.as_bytes());
        self.data.push(0);
    }

    pub fn write_byte_array(&mut self, value: &[u8]) {
        self.write_var_uint(value.len() as u32);
        self.data.extend_from_slice(value);
    }
}
