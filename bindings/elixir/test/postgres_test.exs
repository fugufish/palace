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
end
