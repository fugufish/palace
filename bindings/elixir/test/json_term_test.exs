defmodule Palace.JSONTermTest do
  use ExUnit.Case, async: true

  test "accepts nested JSON values" do
    assert :ok = Palace.JSONTerm.validate(%{"items" => [true, false, nil, 1, 1.5, "text", %{"nested" => []}]})
  end

  test "rejects unsupported atoms recursively" do
    for term <- [:not_json, [1, :not_json], %{"nested" => [:not_json]}] do
      assert {:error, :json_unsupported} = Palace.JSONTerm.validate(term)
    end
  end

  test "rejects atom map keys recursively" do
    for term <- [%{foo: 1}, %{"nested" => [%{foo: 1}]}] do
      assert {:error, :json_unsupported} = Palace.JSONTerm.validate(term)
    end
  end

  test "rejects tuples recursively" do
    for term <- [{:a, :b}, %{"nested" => [{:a, :b}]}] do
      assert {:error, :json_unsupported} = Palace.JSONTerm.validate(term)
    end
  end
end
