import java.io.*;
class Blocks {
  void a(Object o) {
    if (o != null) {
      if (o instanceof String s) {
        try {
          String c = s.trim();
          if (c != null) {
            System.out.println(c);
          }
        } catch (RuntimeException e) {
          e.printStackTrace();
        }
      }
    } else {
      o = null;
    }
  }
  void b(Object o) throws Exception {
    while (true) {
      if (o == null)
      {
        if (o instanceof Closeable c)
          c.close();
      }
      else
      {
        o = null;
      }
    }
  }
  void c(String s, int k) {
    String p = "";
    switch (k) {
      case 1:
        if (k > 2) {
          switch (s) {
            case "a":
              p = "A";
              break;
            default:
              break;
          }
        }
        break;
      case 2:
        p = "z";
        break;
    }
    if (k == 5) {
      switch (s) {
        case "a":
          p = "A";
          break;
        default:
          break;
      }
    } else if (k == 6) {
      p = "q";
    }
  }
  void d(String s, int k) {
    String p = "";
    if (k == 5) {
      switch (s) {
        case "a", "b" ->
        {
        }
        default ->
        {
          p = "x";
        }
      }
    }
    else if (k == 6) {
      p = "q";
    }
  }
  String e(java.util.Optional<Object> x) {
    return x
      .map(it -> it instanceof String p
        ? p.trim()
        : null)
      .orElse("");
  }
}
