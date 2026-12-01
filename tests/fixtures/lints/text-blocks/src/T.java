class T {
    int before = 1 / 0;

    String mixed = """
        spaces
	tab
        """;

    String trailing = """
        line with trailing   
        """;

    @SuppressWarnings("text-blocks")
    String quiet = """
        quiet trailing  
        """;

    String both = """
	  a  
        b
        """;

    String clean = """
        fine
        """;

    String escaped = """
        escaped \s
        """;

    String optOut = """
        a
      b\n""";

    int after = 1 / 0;
}
