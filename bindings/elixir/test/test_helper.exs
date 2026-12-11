ExUnit.start()

defmodule Palace.TestSupport do
  def sqlite_path do
    path = Path.join(System.tmp_dir!(), "palace-elixir-#{System.unique_integer([:positive])}.sqlite3")
    ExUnit.Callbacks.on_exit(fn ->
      for suffix <- ["", "-wal", "-shm"] do
        File.rm(path <> suffix)
      end
    end)
    path
  end

  def world, do: "test-#{System.unique_integer([:positive])}"

  def assertion(world, overrides \\ %{}) do
    Map.merge(%{world: world, observer: "observer", subject: "subject", key: nil, at: [1], payload: %{"value" => 1}}, overrides)
  end
end
