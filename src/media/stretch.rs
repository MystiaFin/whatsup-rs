use super::sound::Sample;

// how much is copied at once, and how much of it fades into the next part
const PART_SECONDS: f32 = 0.03;
const FADE_SECONDS: f32 = 0.01;
// how far it looks for a place that fits
const SEARCH_SECONDS: f32 = 0.01;

/*
 * plays faster without a higher voice. short parts are copied and what lies between them
 * is left out, each part begins where the wave looks like the end of the one before
 */
pub struct Stretch {
    part: usize,
    fade: usize,
    search: usize,
    input: Vec<Sample>,
    // the end of the last part, it fades into the next one
    tail: Vec<Sample>,
}

impl Stretch {
    pub fn new(rate: u32) -> Self {
        let count = |seconds: f32| (seconds * rate as f32) as usize;

        Self {
            part: count(PART_SECONDS),
            fade: count(FADE_SECONDS),
            search: count(SEARCH_SECONDS),
            input: Vec::new(),
            tail: Vec::new(),
        }
    }

    pub fn forget(&mut self) {
        self.input.clear();
        self.tail.clear();
    }

    pub fn add(&mut self, samples: Vec<Sample>, speed: f32) -> Vec<Sample> {
        if speed == 1.0 && self.input.is_empty() && self.tail.is_empty() {
            return samples;
        }

        self.input.extend(samples);

        // back to normal, what is left goes out as it is
        if speed == 1.0 {
            let mut output = Vec::new();
            self.copy_part(0, self.input.len(), &mut output);
            self.input.clear();

            return output;
        }

        let step = (self.part as f32 * speed) as usize;
        let mut output = Vec::new();
        let mut start = 0;

        while start + step.max(self.search + self.part + self.fade) <= self.input.len() {
            let offset = start + self.find_offset(start);

            self.copy_part(offset, offset + self.part, &mut output);
            self.tail = self.input[offset + self.part..][..self.fade].to_vec();
            start += step;
        }

        self.input.drain(..start);

        output
    }

    fn copy_part(&mut self, start: usize, end: usize, output: &mut Vec<Sample>) {
        let part = &self.input[start..end];
        let tail = std::mem::take(&mut self.tail);

        for (place, sample) in part.iter().enumerate() {
            let Some(old) = tail.get(place) else {
                output.push(*sample);
                continue;
            };

            let share = place as f32 / tail.len() as f32;

            output.push([
                old[0] + (sample[0] - old[0]) * share,
                old[1] + (sample[1] - old[1]) * share,
            ]);
        }
    }

    fn find_offset(&self, start: usize) -> usize {
        // every fourth sample is enough to compare waves
        const STEP: usize = 4;

        let mut best = 0;
        let mut best_match = f32::MIN;

        for offset in (0..self.search).step_by(STEP) {
            let candidate = &self.input[start + offset..];
            let mut product = 0.0;
            let mut loudness = 1e-6;

            for (old, new) in self.tail.iter().zip(candidate).step_by(STEP) {
                product += old[0] * new[0];
                loudness += new[0] * new[0];
            }

            let fits = product / loudness.sqrt();

            if fits > best_match {
                best_match = fits;
                best = offset;
            }
        }

        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 16_000;

    fn tone(count: usize) -> Vec<Sample> {
        let wave = |place| (place as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin();

        (0..count).map(|place| [wave(place); 2]).collect()
    }

    fn count_waves(samples: &[Sample]) -> usize {
        samples
            .windows(2)
            .filter(|pair| pair[0][0] < 0.0 && pair[1][0] >= 0.0)
            .count()
    }

    #[test]
    fn faster_is_shorter_but_not_higher() {
        let mut stretch = Stretch::new(RATE);
        let mut output = Vec::new();

        for piece in tone(RATE as usize * 4).chunks(320) {
            output.extend(stretch.add(piece.to_vec(), 2.0));
        }

        let seconds = output.len() as f32 / RATE as f32;
        assert!((seconds - 2.0).abs() < 0.1, "{seconds}");

        let pitch = count_waves(&output) as f32 / seconds;
        assert!((pitch - 440.0).abs() < 10.0, "{pitch}");

        // nothing jumps where two parts meet
        let largest_step = output
            .windows(2)
            .map(|pair| (pair[1][0] - pair[0][0]).abs())
            .fold(0.0, f32::max);
        assert!(largest_step < 0.25, "{largest_step}");
    }

    #[test]
    fn normal_speed_changes_nothing() {
        let mut stretch = Stretch::new(RATE);

        assert_eq!(stretch.add(tone(500), 1.0), tone(500));
    }
}
