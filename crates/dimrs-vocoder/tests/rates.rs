use dimrs_vocoder::{CodecError, Encoder, FRAME_SAMPLES, Rate, SpeechFrame, Transcoder};

#[test]
fn selecting_interconnect_matches_the_default_encoder_bitstream() {
    let mut original = Encoder::new();
    let mut selectable = Transcoder::new(Rate::Interconnect);
    for index in 0..8 {
        let pcm = std::array::from_fn::<_, FRAME_SAMPLES, _>(|sample| {
            (std::f32::consts::TAU * 150.0 * (index * FRAME_SAMPLES + sample) as f32
                / dimrs_vocoder::SAMPLE_RATE as f32)
                .sin()
                * 0.2
        });
        assert_eq!(
            selectable.encode(&pcm).unwrap(),
            SpeechFrame::Interconnect(original.encode(&pcm).unwrap())
        );
    }
}

#[test]
fn codec_rate_boundaries_reject_cross_rate_frames_and_short_pcm() {
    let mut dispatch = Transcoder::new(Rate::Dispatch);
    let frame = dispatch
        .encode(&vec![0.0; Rate::Dispatch.frame_samples()])
        .unwrap();
    assert_eq!(dispatch.decode(&frame).unwrap().len(), 240);
    let mut interconnect = Transcoder::new(Rate::Interconnect);
    assert!(matches!(
        interconnect.decode(&frame),
        Err(CodecError::RateMismatch { .. })
    ));
    assert!(matches!(
        dispatch.encode(&[0.0; FRAME_SAMPLES]),
        Err(CodecError::FrameLength { .. })
    ));
}
