export interface AttachedFile {
  id: string;
  url: string;
  name: string;
  size: string;
  type: 'image' | 'file';
}

export interface ChatAction {
  label: string;
  sublabel: string;
  icon: string;
  url: string;
}

export interface Message {
  id: string;
  text: string;
  sender: 'user' | 'bot';
  attachments?: AttachedFile[];
  action?: ChatAction;
}

export interface ChatResponse {
  id: string;
  response: string;
  intent: string | null;
  action: ChatAction | null;
}

export interface Greeting {
  name: string | null;
  project: string;
  text: string;
}

export interface Plugin {
  id: string;
  title: string;
  description: string;
  icon: string;
  installed: boolean;
}
