package p;

import static p.Holder.*;
import static p.Holder.Kind.*;

public class User {
  Holder.Kind kind() {
    return VALUE;
  }

  public static void main(String[] args) {
    System.out.println(new User().kind());
  }
}
