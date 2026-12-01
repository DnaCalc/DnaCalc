// dc-vengg: on Windows Event::AfterCalculate is defined by xlOil-COM (Application.AfterCalculate).
// Off Windows there is no COM event source yet (dc-17spk.14); define the event so the core
// links. Nothing fires it, so FPArray / ObjectCache clean-up waits for an explicit fire().
#include <xlOil/Events.h>

namespace xloil
{
  namespace Event
  {
    XLOIL_DEFINE_EVENT(AfterCalculate);
  }
}
