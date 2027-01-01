INSERT INTO sessions (
  id,
  parent_id,
  title,
  created_at,
  last_interaction,
  persona,
  model,
  image_model,
  tts_model,
  cwd
) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?);
