package p;
public class D {
  @Deprecated(since = "1", forRemoval = true)
  public static final int K = 1;
  public enum V {
    @Deprecated(since = "3", forRemoval = true)
    A,
    @Deprecated(since = "4")
    B
  }
}
