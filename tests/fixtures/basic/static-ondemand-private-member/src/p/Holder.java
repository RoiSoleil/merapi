package p;

import java.util.regex.Pattern;

public class Holder {
  private static final Pattern VALUE = Pattern.compile("x");

  public enum Kind { VALUE, OTHER }
}
