defmodule Palace.Native do
  use Rustler,
    otp_app: :palace,
    crate: :palace_nif,
    path: "native/palace_nif",
    features: (if Mix.env() == :test, do: ["test_support"], else: [])

  def open_sqlite(_path), do: :erlang.nif_error(:nif_not_loaded)
  def open_postgres(_url), do: :erlang.nif_error(:nif_not_loaded)
  def assert(_handle, _world, _observer, _subject, _key, _at, _payload), do: :erlang.nif_error(:nif_not_loaded)
  def invalidate(_handle, _world, _request), do: :erlang.nif_error(:nif_not_loaded)
  def revert(_handle, _request), do: :erlang.nif_error(:nif_not_loaded)
  def recall(_handle, _world, _observer, _subject, _options), do: :erlang.nif_error(:nif_not_loaded)
  def recall_all(_handle, _world, _observer, _options), do: :erlang.nif_error(:nif_not_loaded)
  def history(_handle, _world, _filter), do: :erlang.nif_error(:nif_not_loaded)
  def export(_handle, _world), do: :erlang.nif_error(:nif_not_loaded)
  def import(_handle, _world, _document), do: :erlang.nif_error(:nif_not_loaded)
  if Mix.env() == :test do
    def test_hold_sqlite_lock(_path, _millis), do: :erlang.nif_error(:nif_not_loaded)
  end
end
