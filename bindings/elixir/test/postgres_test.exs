defmodule Palace.PostgresTest do
  use ExUnit.Case, async: false
  alias Palace.TestSupport, as: Support

  setup_all do
    %{url: System.fetch_env!("PALACE_TEST_POSTGRES_URL")}
  end

  test "assert and recall against Compose Postgres", %{url: url} do
    {:ok, handle} = Palace.open_postgres(url)
    world = Support.world()
    payload = %{"backend" => "postgres", "values" => [1, true, nil]}
    {:ok, %{seq: 1}} = Palace.assert(handle, Support.assertion(world, %{payload: payload}))
    {:ok, %{memories: [%{payload: ^payload}]}} = Palace.recall(handle, %{world: world, observer: "observer", subject: "subject", at: [1]})
  end

  test "SQLite-to-Postgres export/import round trip", %{url: url} do
    source_world = pg_world()
    {:ok, source_handle} = Palace.open_sqlite(Support.sqlite_path())
    {:ok, _} = Palace.assert(source_handle, Support.assertion(source_world))
    {:ok, document} = Palace.export(source_handle, source_world)

    {:ok, dest_handle} = Palace.open_postgres(url)
    assert {:ok, %{head_seq: _}} = Palace.import(dest_handle, source_world, document)
  end

  test "Postgres-to-SQLite export/import round trip", %{url: url} do
    source_world = pg_world()
    {:ok, source_handle} = Palace.open_postgres(url)
    {:ok, _} = Palace.assert(source_handle, Support.assertion(source_world))
    {:ok, document} = Palace.export(source_handle, source_world)

    {:ok, dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    assert {:ok, %{head_seq: _}} = Palace.import(dest_handle, source_world, document)
  end

  test "Postgres-to-Postgres export/import round trip", %{url: url} do
    source_world = pg_world()
    {:ok, source_handle} = Palace.open_postgres(url)
    {:ok, _} = Palace.assert(source_handle, Support.assertion(source_world))
    {:ok, document} = Palace.export(source_handle, source_world)

    dest_world = pg_world()
    {:ok, dest_handle} = Palace.open_postgres(url)
    assert {:ok, %{head_seq: _}} = Palace.import(dest_handle, dest_world, document)
  end

  test "recall results are equal after Postgres-to-SQLite import", %{url: url} do
    source_world = pg_world()
    {:ok, source_handle} = Palace.open_postgres(url)

    {:ok, _} =
      Palace.assert(source_handle, Support.assertion(source_world, %{payload: %{"value" => "pg-to-sqlite"}}))

    {:ok, before} =
      Palace.recall(source_handle, %{world: source_world, observer: "observer", subject: "subject", at: [1]})

    {:ok, document} = Palace.export(source_handle, source_world)

    {:ok, dest_handle} = Palace.open_sqlite(Support.sqlite_path())
    {:ok, _} = Palace.import(dest_handle, source_world, document)

    {:ok, after_import} =
      Palace.recall(dest_handle, %{world: source_world, observer: "observer", subject: "subject", at: [1]})

    assert before == after_import
  end

  # Unlike Support.sqlite_path()'s fresh tmp file per test, the Compose Postgres
  # database persists across separate `mix test` runs, so System.unique_integer/1
  # alone (which resets per BEAM start) can collide with a prior run's worlds;
  # mix in wall-clock time to keep these import destinations empty across runs.
  defp pg_world, do: "pg-#{System.os_time(:nanosecond)}-#{System.unique_integer([:positive])}"
end
