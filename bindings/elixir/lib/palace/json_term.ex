defmodule Palace.JSONTerm do
  def validate(_term), do: {:error, :json_unsupported}
end
