import java.util.ArrayList;
import java.util.List;
class S implements java.io.Serializable {
  private static final long serialVersionUID = 1L;
  @SuppressWarnings({ "serial", "RedundantSuppression" })
  final List<String> list = null;
  @SuppressWarnings("serial")
  Object o = new ArrayList<String>() {
  };
  @SuppressWarnings("serial")
  Object p = new Exception() {
  };
  @SuppressWarnings("serial")
  class E extends Exception {
  }
  @SuppressWarnings("serial")
  void m() {
  }
}
