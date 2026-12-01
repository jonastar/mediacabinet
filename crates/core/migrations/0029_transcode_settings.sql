-- Transcoding hardware picked in Manage → Transcoding (docs/transcoding.md).
-- NULL is auto: found by trying each at startup. CABINET_HWACCEL and
-- CABINET_TONEMAP, when set, win over these.

-- `none`, `nvenc`, `qsv` or `vaapi:<device>`.
ALTER TABLE server_setting ADD COLUMN transcode_encoder TEXT;
-- `libplacebo`, `tonemapx` or `zscale`.
ALTER TABLE server_setting ADD COLUMN transcode_tonemapper TEXT;
-- Decode on the GPU the codecs a test shows it can, when tone mapping there.
ALTER TABLE server_setting ADD COLUMN transcode_gpu_decode INTEGER NOT NULL DEFAULT 1
    CHECK (transcode_gpu_decode IN (0, 1));
