defmodule Palace.MixProject do
  use Mix.Project

  def project do
    [
      app: :palace,
      version: "0.1.0",
      elixir: "~> 1.18",
      deps: deps()
    ]
  end

  def application, do: [extra_applications: [:logger]]

  defp deps, do: [{:rustler, "~> 0.38", runtime: false}]
end
