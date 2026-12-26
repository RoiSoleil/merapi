import java.util.concurrent.StructuredTaskScope; import java.util.concurrent.StructuredTaskScope.Joiner; import static java.util.concurrent.StructuredTaskScope.open;
import java.lang.LazyConstant;
import java.util.concurrent.*;
class P {
  Object t = StructuredTaskScope.class; Object u = java.util.concurrent.StructuredTaskScope.class;
  StructuredTaskScope<String, Void, Exception> f;
  void m(StructuredTaskScope.Joiner<String, Void, Exception> j, StructuredTaskScope.Subtask<String> s) throws Exception {
    try (StructuredTaskScope<String, Void, ?> x = null) { }
    s.get(); s.state();
    LazyConstant<String> k = LazyConstant.of(() -> "a"); k.get();
    var l = java.util.List.ofLazy(3, i -> i);
  }
 abstract class I implements StructuredTaskScope.Subtask<String> { I() { super(); } }
}
